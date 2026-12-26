use std::{
    fmt::Write,
    fs, io,
    path::{Path, PathBuf},
};

use cargohold_contracts::{
    Error, Result,
    db::{CreateMigration, CreatedMigration, Prompt},
    now_iso,
};
use cargohold_sql::{Dialect, Store};
use tracing::info;

use crate::{
    diff::{Mode, changes},
    predefined::{self, Code, Created},
    snapshot::Snapshot,
    sqlite,
    statement::sql,
};

fn failed(path: &Path) -> impl FnOnce(io::Error) -> Error {
    move |error| Error::internal(format!("{}: {error}", path.display()))
}

fn files(directory: &Path, extension: &str) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(directory).map_err(failed(directory))? {
        let path = entry.map_err(failed(directory))?.path();
        if path.extension().is_some_and(|it| it == extension) {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn latest_snapshot(directory: &Path) -> Result<Option<String>> {
    let Some(file) = files(directory, "json")?.pop() else {
        return Ok(None);
    };
    fs::read_to_string(&file).map_err(failed(&file)).map(Some)
}

pub(crate) fn raw_string(text: &str) -> String {
    let mut fence = String::from("#");
    while text.contains(&format!("\"{fence}")) {
        fence.push('#');
    }
    format!("r{fence}\"\n{text}\n\"{fence}")
}

fn script(sql: &[String]) -> String {
    if sql.is_empty() {
        return String::new();
    }
    let sql = raw_string(&sql.join("\n"));
    format!("    req.execute_script(\n        {sql},\n    )\n    .await")
}

fn function(name: &str, code: &Code) -> String {
    let body = match code {
        Code::Script(sql) => script(sql),
        Code::Predefined(migration) => {
            format!("    req.predefined_migration({migration})\n    .await")
        }
        Code::Nothing(_) => String::new(),
    };
    let (req, body) = match (body.as_str(), code) {
        ("", Code::Nothing(reason)) if !reason.is_empty() => {
            ("_req", format!("    // {reason}\n    Ok(())"))
        }
        ("", _) => ("_req", "    // Migration code\n    Ok(())".into()),
        _ => ("req", body),
    };
    format!("\npub async fn {name}({req}: Req) -> Result<()> {{\n{body}\n}}\n")
}

fn is_empty(code: &Code) -> bool {
    matches!(code, Code::Script(sql) if sql.is_empty())
}

fn write_index(directory: &Path) -> Result<()> {
    let names = files(directory, "rs")?.into_iter().filter_map(|file| {
        let name = file.file_stem()?.to_str()?.to_string();
        (name != "mod").then_some(name)
    });
    let names: Vec<_> = names.collect();
    let mut index = String::from("use cargohold::db::Migration;\n");
    for name in &names {
        let _ = write!(index, "\n#[path = \"{name}.rs\"]\nmod m{name};");
    }
    index += "\n\n#[rustfmt::skip]\npub fn all() -> Vec<Migration> {\n    vec![\n";
    for name in &names {
        let _ = write!(
            index,
            "        Migration::new(\n            \"{name}\",\n            m{name}::up,\n            m{name}::down,\n        ),\n"
        );
    }
    index += "    ]\n}\n";
    let path = directory.join("mod.rs");
    fs::write(&path, index).map_err(failed(&path))
}

fn timestamp() -> String {
    let now: String = now_iso().chars().filter(char::is_ascii_digit).collect();
    format!("{}_{}", &now[..8], &now[8..14])
}

fn file_name(name: Option<&str>) -> String {
    let name = name.unwrap_or_default().chars();
    let name = name.map(|letter| match letter {
        'a'..='z' | 'A'..='Z' | '0'..='9' => letter,
        _ => '_',
    });
    let name: String = name.collect();
    match name.as_str() {
        "" => timestamp(),
        name => format!("{}_{name}", timestamp()),
    }
}

fn next(store: &Store, before: Option<Snapshot>, prompt: Option<&dyn Prompt>) -> Result<Created> {
    let is_first = before.is_none();
    let mut before = before.unwrap_or_default();
    let after = Snapshot::of(&store.schema, &before)?;
    if is_first {
        before.schemas.clone_from(&after.schemas);
    }
    let between = |before, after| {
        let statements = changes(before, after, Mode::Migration, prompt)?;
        Ok::<_, Error>(Code::Script(sql(&statements)))
    };
    Ok(Created {
        up: between(&before, &after)?,
        down: between(&after, &before)?,
        snapshot: Some(after.to_json()?),
    })
}

fn next_sqlite(
    store: &Store,
    before: Option<sqlite::Snapshot>,
    prompt: Option<&dyn Prompt>,
) -> Result<Created> {
    let before = before.unwrap_or_default();
    let after = sqlite::Snapshot::of(&store.schema, &before)?;
    let between = |before, after| {
        let changes = sqlite::changes(before, after, prompt)?;
        Ok::<_, Error>(Code::Script(sqlite::sql(&changes)))
    };
    Ok(Created {
        up: between(&before, &after)?,
        down: between(&after, &before)?,
        snapshot: Some(after.to_json()?),
    })
}

pub fn create(directory: &Path, store: &Store, args: &CreateMigration) -> Result<CreatedMigration> {
    fs::create_dir_all(directory).map_err(failed(directory))?;
    let before = latest_snapshot(directory)?;
    let prompt = args.prompt.as_deref();
    let source = args.file.as_ref().or(args.migration_name.as_ref());
    let predefined = match source {
        Some(source) => predefined::named(&predefined::NAMES, source, args.file.is_some())?,
        None => None,
    };
    let before = before.as_deref();
    let code = match store.schema.options.dialect {
        Dialect::Postgres => {
            let before = before.map(Snapshot::from_json).transpose()?;
            match predefined {
                Some(name) => predefined::create(name, store, before, prompt)?,
                None => next(store, before, prompt)?,
            }
        }
        Dialect::Sqlite => {
            let before = before.map(sqlite::Snapshot::from_json).transpose()?;
            match predefined {
                Some(name) => sqlite::create(name, store, before)?,
                None => next_sqlite(store, before, prompt)?,
            }
        }
    };
    let is_empty = is_empty(&code.up) && is_empty(&code.down);
    if is_empty && !args.force_accept_warning {
        let question =
            "No schema changes detected. Would you like to create a blank migration file?";
        let is_wanted = match prompt {
            Some(prompt) if !args.skip_empty => prompt.confirm(question)?,
            _ => false,
        };
        if !is_wanted {
            return Ok(CreatedMigration::default());
        }
    }
    let name = args.migration_name.as_deref().or(predefined);
    write_migration(directory, name, &code)
}

pub fn write_migration(
    directory: &Path,
    name: Option<&str>,
    code: &Created,
) -> Result<CreatedMigration> {
    fs::create_dir_all(directory).map_err(failed(directory))?;
    let name = file_name(name);
    if let Some(snapshot) = &code.snapshot {
        let path = directory.join(format!("{name}.json"));
        fs::write(&path, snapshot).map_err(failed(&path))?;
    }
    let path = directory.join(format!("{name}.rs"));
    let is_predefined = |code| matches!(code, &Code::Predefined(_));
    let import = match is_predefined(&code.up) || is_predefined(&code.down) {
        true => "Req, Result, db::PredefinedMigration",
        false => "Req, Result",
    };
    let source = format!(
        "use cargohold::{{{import}}};\n{}{}",
        function("up", &code.up),
        function("down", &code.down),
    );
    fs::write(&path, source).map_err(failed(&path))?;
    let is_first = !directory.join("mod.rs").exists();
    write_index(directory)?;
    info!("Migration created at {}", path.display());
    if is_first {
        info!("Add .migrations(migrations::all()) to the database in your config to run it.");
    }
    Ok(CreatedMigration {
        created: true,
        path: Some(path.display().to_string()),
    })
}
