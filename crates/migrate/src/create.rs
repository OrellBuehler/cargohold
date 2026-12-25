use std::{
    fmt::Write,
    fs, io,
    path::{Path, PathBuf},
};

use cargohold_contracts::{
    Error, Result,
    db::{CreateMigration, CreatedMigration},
    now_iso,
};
use cargohold_sql::Schema;
use tracing::info;

use crate::{
    diff::{Mode, changes},
    snapshot::Snapshot,
    statement::sql,
};

struct Code {
    up: String,
    down: String,
}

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

fn latest_snapshot(directory: &Path) -> Result<Snapshot> {
    match files(directory, "json")?.pop() {
        Some(file) => Snapshot::from_json(&fs::read_to_string(&file).map_err(failed(&file))?),
        None => Ok(Snapshot::default()),
    }
}

fn raw_string(text: &str) -> String {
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

fn function(name: &str, body: &str) -> String {
    let (req, body) = match body {
        "" => ("_req", "    // Migration code\n    Ok(())"),
        body => ("req", body),
    };
    format!("\npub async fn {name}({req}: Req) -> Result<()> {{\n{body}\n}}\n")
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

pub fn create(
    directory: &Path,
    schema: &Schema,
    args: &CreateMigration,
) -> Result<CreatedMigration> {
    fs::create_dir_all(directory).map_err(failed(directory))?;
    let before = latest_snapshot(directory)?;
    let after = Snapshot::of(schema, &before)?;
    let prompt = args.prompt.as_deref();
    let between = |before, after| {
        let statements = changes(before, after, Mode::Migration, prompt)?;
        Ok::<_, Error>(script(&sql(&statements)))
    };
    let code = Code {
        up: between(&before, &after)?,
        down: between(&after, &before)?,
    };
    let is_empty = code.up.is_empty() && code.down.is_empty();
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
    let name = file_name(args.migration_name.as_deref());
    let path = directory.join(format!("{name}.json"));
    fs::write(&path, after.to_json()?).map_err(failed(&path))?;
    let path = directory.join(format!("{name}.rs"));
    let source = format!(
        "use cargohold::{{Req, Result}};\n{}{}",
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
