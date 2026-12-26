use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

fn add(dir: &Path, prefix: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type()?.is_dir() {
            add(&entry.path(), &format!("{name}/"), files)?;
        } else {
            files.push((name, entry.path()));
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-env-changed=CARGOHOLD_PANEL_DIR");
    let own = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("files");
    let dir = match env::var_os("CARGOHOLD_PANEL_DIR") {
        Some(dir) => {
            println!("cargo::rerun-if-changed={}", Path::new(&dir).display());
            fs::canonicalize(&dir).map_err(|error| {
                let dir = Path::new(&dir).display();
                io::Error::other(format!("CARGOHOLD_PANEL_DIR is {dir}: {error}"))
            })?
        }
        None => {
            println!("cargo::rerun-if-changed={}", own.display());
            own.join("dist")
        }
    };
    let mut files = Vec::new();
    if dir.is_dir() {
        add(&dir, "", &mut files)?;
    }
    files.sort();
    let entries = files
        .iter()
        .map(|(name, path)| format!("({name:?}, include_bytes!({path:?})),\n"));
    let list = format!("&[{}]", entries.collect::<String>());
    let out = env::var("OUT_DIR").unwrap_or_default();
    fs::write(Path::new(&out).join("files.rs"), list)
}
