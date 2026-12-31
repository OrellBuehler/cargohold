use std::{
    fs,
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::Path,
    process::Command,
    time::Duration,
};

use cargohold_contracts::{Error, Result};

const NAME: &str = "cargohold-template";
const ANSWER_TIME: Duration = Duration::from_millis(200);
const MAX_PORTS: usize = 100;
const PORTS: [u16; 2] = [5432, 27017];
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

fn free_port(first: u16) -> Option<u16> {
    let is_free = |port: &u16| {
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, *port));
        TcpStream::connect_timeout(&address, ANSWER_TIME).is_err()
            && TcpListener::bind(address).is_ok()
    };
    (first..).take(MAX_PORTS).find(is_free)
}

fn choose_port(files: &mut Files, find: impl Fn(u16) -> Option<u16>) -> Option<(u16, u16)> {
    let compose = files.iter().find(|(path, _)| *path == "docker-compose.yml");
    let (_, compose) = compose?;
    let port = PORTS
        .into_iter()
        .find(|port| compose.contains(&published(*port, *port)))?;
    let free = find(port).filter(|free| *free != port)?;
    for (path, content) in files {
        match *path {
            "docker-compose.yml" => {
                *content = content.replace(&published(port, port), &published(free, port));
            }
            ".env.example" => {
                let (own, new) = (format!("127.0.0.1:{port}"), format!("127.0.0.1:{free}"));
                *content = content.replace(&own, &new);
            }
            _ => {}
        }
    }
    Some((port, free))
}

fn published(port: u16, inside: u16) -> String {
    format!("127.0.0.1:{port}:{inside}")
}

pub(crate) fn write_app(folder: &Path, mut files: Files) -> Result<()> {
    if let Some((taken, port)) = choose_port(&mut files, free_port) {
        println!("Port {taken} is taken on this computer, so the app's database gets port {port}.");
    }
    let write = |path: &str, content: &str| -> Result<()> {
        let path = folder.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        Ok(fs::write(path, content)?)
    };
    for (path, content) in &files {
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
    if let Err(reason) = complete_lock(folder) {
        eprintln!(
            "Cargo.lock misses packages, so a build with --locked fails. Run `cargo update \
             --workspace` in {} with a connection to the network.\n{reason}",
            folder.display()
        );
    }
    Ok(())
}

fn complete_lock(folder: &Path) -> std::result::Result<(), String> {
    let output = Command::new("cargo")
        .args(["update", "--workspace"])
        .current_dir(folder)
        .output()
        .map_err(|error| format!("cargo does not start: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&output.stderr);
    let start = text.find("error").unwrap_or_default();
    Err(text[start..].trim().to_string())
}

pub(crate) fn create(folder: &Path, checkout: Option<&Path>) -> Result<String> {
    let name = package_name(folder)?;
    check_new(folder)?;
    write_app(folder, app_files(&name, checkout)?)?;
    Ok(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_database_gets_a_free_port() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(free_port(port).is_none_or(|free| free > port));

        let mut files = app_files("shop", None).unwrap();
        assert_eq!(choose_port(&mut files, Some), None);
        assert_eq!(choose_port(&mut files, |_| Some(5434)), Some((5432, 5434)));
        let file = |path: &str| {
            let file = files.iter().find(|(own, _)| *own == path);
            &*file.unwrap().1
        };
        assert!(file("docker-compose.yml").contains("- 127.0.0.1:5434:5432\n"));
        assert!(file(".env.example").contains("@127.0.0.1:5434/shop\n"));
    }
}
