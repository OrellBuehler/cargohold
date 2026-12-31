use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use cargohold_contracts::{Error, Result};
use cargohold_port::{
    output::Target,
    tool::{Port, Ported, port},
};

use crate::create::{Files, app_files, check_new, package_name, write_app};

pub(crate) const USAGE: &str = "Usage: cargohold port <Payload app> <folder> [options]

Creates an app in <folder> with the config of a Payload app as Rust code in src/app.
Run it again after a change of the Payload app. What you changed in src/app stays.

  --config <file>     the file that calls buildConfig, if it is not found by itself
  --capture <name>    another function that takes the config, like buildConfig
  --panel <folder>    packages/panel of Cargohold, to check the app's admin components with Bun";
const MAIN: &str = include_str!("../template/port/main.rs");
const MONGODB: &str = include_str!("../template/port/mongodb.yml");
const COLLECTIONS: &str =
    "Collections are in `src/collections`, the rest of the settings in `src/config.rs`.";
const COMPOSE: &str = "docker compose up -d\n";

fn database_variable(variables: &[String]) -> &str {
    let is_url = |name: &&String| name.contains("DATABASE_UR") || name.contains("POSTGRES_UR");
    let names = || variables.iter().filter(is_url);
    let known = names().find(|name| *name == "DATABASE_URL");
    known
        .or_else(|| names().next())
        .map_or("DATABASE_URL", String::as_str)
}

pub(crate) fn ported_files(name: &str, checkout: Option<&Path>, ported: &Ported) -> Result<Files> {
    let mut files = app_files(name, checkout)?;
    files.retain(|(path, _)| !path.starts_with("src/"));
    let config = format!("app::{}", ported.config);
    files.push(("src/main.rs", MAIN.replace("app::config", &config)));
    let kind = match ported.database.as_deref() {
        Some("mongoose") => "mongodb",
        Some(name) if name.contains("sqlite") => "sqlite",
        _ => "postgres",
    };
    let is_sqlite = kind == "sqlite";
    if is_sqlite {
        files.retain(|(path, _)| *path != "docker-compose.yml");
    }
    let variables = &ported.written.variables;
    let database = database_variable(variables);
    let known = ["NODE_ENV", "PAYLOAD_SECRET", database];
    let others: String = variables
        .iter()
        .filter(|name| !known.contains(&name.as_str()))
        .map(|name| format!("# {name}=\n"))
        .collect();
    for (path, content) in &mut files {
        match *path {
            ".env.example" => {
                let address = match kind {
                    "mongodb" => Some(format!("mongodb://127.0.0.1:27017/{name}")),
                    "sqlite" => Some(format!("file:./{name}.db")),
                    _ => None,
                };
                if let Some(address) = address {
                    let line = content.lines().next().unwrap_or_default();
                    *content = content.replace(line, &format!("DATABASE_URL={address}"));
                }
                content.push_str(&others);
            }
            ".gitignore" if is_sqlite => content.push_str("*.db*\n"),
            "README.md" => {
                *content = content.replace(
                    COLLECTIONS,
                    "The code of the original app is in `src/app`, with the same folders. `src/app/port-report.md` lists what is left to do.",
                );
                if is_sqlite {
                    *content = content.replace(COMPOSE, "");
                }
            }
            "docker-compose.yml" if kind == "mongodb" => *content = MONGODB.into(),
            "src/main.rs" => *content = content.replace("postgres", kind),
            _ => {}
        }
        if matches!(*path, ".env.example" | "src/main.rs") {
            *content = content.replace("DATABASE_URL", database);
        }
    }
    Ok(files)
}

fn copy_missing(from: &Path, to: &Path, skipped: &[PathBuf]) -> Result<usize> {
    let mut copied = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type()?.is_dir() {
            if !skipped.contains(&from) {
                copied += copy_missing(&from, &to, skipped)?;
            }
        } else if from.is_file() && !fs::exists(&to)? {
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&from, &to)?;
            copied += 1;
        }
    }
    Ok(copied)
}

pub(crate) fn port_app(arguments: &[String]) -> Result<ExitCode> {
    let mut paths = Vec::new();
    let mut configs = Vec::new();
    let mut captures = Vec::new();
    let mut panel = None;
    let mut checkout = None;
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        let mut value = || {
            let value = arguments.next().cloned();
            value.ok_or_else(|| Error::internal(format!("{argument} needs a value\n\n{USAGE}")))
        };
        match argument.as_str() {
            "--config" => configs.push(value()?.into()),
            "--capture" => captures.push(value()?),
            "--panel" => panel = Some(value()?.into()),
            "--checkout" => checkout = Some(value()?),
            option if option.starts_with("--") => return Err(Error::internal(USAGE)),
            path => paths.push(Path::new(path)),
        }
    }
    let [original, folder] = paths.as_slice() else {
        return Err(Error::internal(USAGE));
    };
    let name = package_name(folder)?;
    let app = folder.join("src/app");
    let is_new = !app.join("port-report.md").exists();
    if is_new {
        check_new(folder)?;
    }
    let mut target = Target::new(app.clone());
    target.panel = panel;
    let ported = port(&Port {
        root: original.to_path_buf(),
        configs,
        captures,
        data: None,
        target,
    })
    .map_err(|error| Error::internal(error.to_string()))?;
    if is_new {
        let files = ported_files(&name, checkout.as_deref().map(Path::new), &ported)?;
        write_app(folder, files)?;
    }
    for item in &ported.written.kept {
        println!("Kept your change: {item}");
    }
    let public = original.join("public");
    if public.is_dir() {
        let uploads: Vec<_> = ported
            .uploads
            .iter()
            .map(|own| original.join(own))
            .collect();
        let copied = copy_missing(&public, &folder.join("public"), &uploads)?;
        if copied > 0 {
            println!("Copied {copied} files of the folder public.");
        }
    }
    let counts = &ported.counts;
    println!(
        "Ported {} collections, {} globals, {} blocks and {} of {} functions to {}.",
        counts.collections,
        counts.globals,
        counts.blocks,
        counts.converted_functions + counts.functions_by_hand,
        counts.functions,
        app.display()
    );
    let left: usize = ported.left.iter().map(|(_, count)| count).sum();
    if left > 0 {
        println!(
            "{left} things are left to do, see {}.",
            app.join("port-report.md").display()
        );
    }
    for patch in &ported.written.patches {
        println!("Not ported, check what the app needs of it: {patch}");
    }
    if is_new {
        let settings = fs::read_to_string(folder.join(".env"))?;
        if settings.lines().any(|line| line.starts_with("# ")) {
            println!(
                "Copy the values of the app's other variables to {}/.env.",
                folder.display()
            );
        }
        let has_compose = fs::exists(folder.join("docker-compose.yml"))?;
        println!(
            "\nStart it with:\n\n  cd {}\n{}  cargohold dev",
            folder.display(),
            if has_compose {
                "  docker compose up -d\n"
            } else {
                ""
            }
        );
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use cargohold_port::{emit::Counts, output::Written};

    use super::*;

    fn files(database: &str, variables: &[&str]) -> Vec<(&'static str, String)> {
        let ported = Ported {
            config: "payload_config::config".into(),
            database: Some(database.into()),
            uploads: Vec::new(),
            written: Written {
                files: 1,
                kept: Vec::new(),
                patches: Vec::new(),
                variables: variables.iter().map(ToString::to_string).collect(),
            },
            counts: Counts::default(),
            left: Vec::new(),
        };
        ported_files("shop", None, &ported).unwrap()
    }

    fn file<'f>(files: &'f [(&'static str, String)], path: &str) -> &'f str {
        let file = files.iter().find(|(own, _)| *own == path);
        file.map_or("", |(_, content)| content)
    }

    #[test]
    fn an_app_gets_the_variables_of_the_original() {
        let files = files("postgres", &["DATABASE_URI", "NODE_ENV", "SHOP_URL"]);
        assert_eq!(
            file(&files, ".env.example"),
            "DATABASE_URI=postgres://postgres:postgres@127.0.0.1:5432/shop\n\
             PAYLOAD_SECRET=YOUR_SECRET_HERE\n\
             # SHOP_URL=\n"
        );
        let main = file(&files, "src/main.rs");
        assert!(main.contains("env::var(\"DATABASE_URI\")"));
        assert!(main.contains("app::payload_config::config(Config::new(secret, postgres(url)))"));
        assert!(file(&files, "README.md").contains("src/app/port-report.md"));
        assert!(!file(&files, "docker-compose.yml").is_empty());
        let sources = files.iter().filter(|(path, _)| path.starts_with("src/"));
        assert_eq!(sources.count(), 1);
    }

    #[test]
    fn public_files_are_copied_once() {
        let folder = std::env::temp_dir().join(format!("cargohold-copy-{}", std::process::id()));
        let (from, to) = (folder.join("from"), folder.join("to"));
        for path in ["logo.svg", "icons/a.png", "media/upload.jpg"] {
            let path = from.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "original").unwrap();
        }
        fs::create_dir_all(&to).unwrap();
        fs::write(to.join("logo.svg"), "changed").unwrap();
        let skipped = [from.join("media")];
        assert_eq!(copy_missing(&from, &to, &skipped).unwrap(), 1);
        assert_eq!(copy_missing(&from, &to, &skipped).unwrap(), 0);
        assert_eq!(fs::read(to.join("logo.svg")).unwrap(), b"changed");
        assert_eq!(fs::read(to.join("icons/a.png")).unwrap(), b"original");
        assert!(!to.join("media").exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_app_with_mongodb_starts_it_in_docker() {
        let files = files("mongoose", &["DATABASE_URL"]);
        let settings = file(&files, ".env.example");
        assert!(settings.starts_with("DATABASE_URL=mongodb://127.0.0.1:27017/shop\n"));
        assert!(file(&files, "src/main.rs").contains("Config::new(secret, mongodb(url))"));
        assert!(file(&files, "docker-compose.yml").contains("image: mongo:8"));
        assert!(file(&files, "README.md").contains("docker compose up -d"));
    }

    #[test]
    fn an_app_with_sqlite_needs_no_docker() {
        let files = files("sqlite", &["DATABASE_URL"]);
        assert!(file(&files, ".env.example").starts_with("DATABASE_URL=file:./shop.db\n"));
        assert!(file(&files, "src/main.rs").contains("use cargohold::{Config, sqlite};"));
        assert!(file(&files, "docker-compose.yml").is_empty());
        assert!(!file(&files, "README.md").contains("docker compose"));
    }
}
