use std::{fs, path::Path, process::Command};

use cargohold_contracts::{Error, Result};

const NAME: &str = "cargohold-template";
const SOURCE: &str = "git = \"https://github.com/OrellBuehler/cargohold\"";
const RELEASE: Option<&str> = option_env!("CARGOHOLD_RELEASE");

macro_rules! template {
    ($($name:literal $(from $source:literal)?,)+) => {
        &[$((
            $name,
            template!(@ $name $($source)?),
        ),)+]
    };
    (@ $name:literal) => {
        include_str!(concat!("../template/", $name))
    };
    (@ $name:literal $source:literal) => {
        include_str!(concat!("../", $source))
    };
}

const FILES: &[(&str, &str)] = template! {
    "Cargo.lock" from "../../Cargo.lock",
    "Cargo.toml" from "template/_Cargo.toml",
    "Dockerfile",
    "README.md",
    "deny.toml" from "../../deny.toml",
    "docker-compose.yml",
    "rust-toolchain.toml" from "../../rust-toolchain.toml",
    ".dockerignore" from "template/_dockerignore",
    ".env.example" from "template/_env.example",
    ".gitignore" from "template/_gitignore",
    ".github/reviewed-by-cargohold.txt" from "../../.github/unsafe-dependencies.txt",
    ".github/scripts/dependencies.py" from "../../.github/scripts/dependencies.py",
    ".github/workflows/ci.yml",
    ".github/workflows/images.yml",
    "src/main.rs",
    "src/config.rs",
    "src/collections/folders.rs",
    "src/collections/media.rs",
    "src/collections/mod.rs",
    "src/collections/tags.rs",
    "src/collections/users.rs",
    "src/migrations/mod.rs",
};

pub(crate) fn package_name(folder: &Path) -> Result<String> {
    let folder = std::path::absolute(folder)?;
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let name: String = name
        .to_lowercase()
        .chars()
        .map(|char| {
            if char.is_ascii_alphanumeric() {
                char
            } else {
                '-'
            }
        })
        .collect();
    let name = name.trim_matches('-');
    if !name.starts_with(|first: char| first.is_ascii_alphabetic()) || name == "cargohold" {
        return Err(Error::internal(format!(
            "\"{name}\" cannot be the name of an app. Choose a folder that starts with a letter."
        )));
    }
    Ok(name.into())
}

fn secret() -> Result<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes)
        .map_err(|error| Error::internal(format!("Cannot make a secret: {error}")))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

pub(crate) type Files = Vec<(&'static str, String)>;

pub(crate) fn app_files(name: &str, checkout: Option<&Path>) -> Result<Files> {
    let mut files = Vec::new();
    for (path, content) in FILES {
        let mut content = content.replace(NAME, name);
        match (*path, checkout) {
            ("Cargo.toml", Some(checkout)) => {
                let checkout = std::path::absolute(checkout.join("crates/cargohold"))?;
                let source = format!("path = {:?}", checkout.to_string_lossy());
                content = content.replace(SOURCE, &source);
            }
            ("Cargo.toml", None) => {
                if let Some(tag) = RELEASE.filter(|tag| !tag.is_empty()) {
                    content = content.replace(SOURCE, &format!("{SOURCE}, tag = {tag:?}"));
                }
            }
            ("deny.toml", _) => {
                let repository = SOURCE.trim_start_matches("git = ");
                let denied = "unknown-git = \"deny\"";
                let allowed = format!("{denied}\nallow-git = [{repository}]");
                content = content.replace(denied, &allowed);
            }
            _ => {}
        }
        files.push((*path, content));
    }
    Ok(files)
}

pub(crate) fn check_new(folder: &Path) -> Result<()> {
    if folder.exists() && fs::read_dir(folder)?.next().is_some() {
        return Err(Error::internal(format!(
            "The folder {} is not empty.",
            folder.display()
        )));
    }
    Ok(())
}

pub(crate) fn write_app(folder: &Path, files: &Files) -> Result<()> {
    let write = |path: &str, content: &str| -> Result<()> {
        let path = folder.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        Ok(fs::write(path, content)?)
    };
    for (path, content) in files {
        write(path, content)?;
        if *path == ".env.example" {
            write(".env", &content.replace("YOUR_SECRET_HERE", &secret()?))?;
        }
    }
    write(".github/unsafe-dependencies.txt", "")?;
    let _ = Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(folder)
        .status();
    Ok(())
}

pub(crate) fn create(folder: &Path, checkout: Option<&Path>) -> Result<String> {
    let name = package_name(folder)?;
    check_new(folder)?;
    write_app(folder, &app_files(&name, checkout)?)?;
    Ok(name)
}
