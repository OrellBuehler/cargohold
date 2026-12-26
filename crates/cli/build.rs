use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

const SOURCE: [&str; 6] = [
    "LICENSE-payload.md",
    "bun.lock",
    "bunfig.toml",
    "package.json",
    "src",
    "tsconfig.json",
];

fn is_source(name: &str) -> bool {
    SOURCE.contains(&name) || name.ends_with(".ts") && name != "e2e.ts"
}

fn add(path: &Path, name: &str, files: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let inner = entry.file_name();
            add(
                &entry.path(),
                &format!("{name}/{}", inner.to_string_lossy()),
                files,
            )?;
        }
    } else if !name.contains(".test.") {
        files.push((name.trim_start_matches('/').to_owned(), path.to_owned()));
    }
    Ok(())
}

fn write(list: &str, mut files: Vec<(String, PathBuf)>) -> io::Result<()> {
    files.sort();
    let entries = files
        .iter()
        .map(|(name, path)| format!("({name:?}, include_bytes!({path:?})),\n"));
    let text = format!("&[{}]", entries.collect::<String>());
    let out = env::var("OUT_DIR").unwrap_or_default();
    fs::write(Path::new(&out).join(list), text)
}

fn main() -> io::Result<()> {
    println!("cargo::rerun-if-env-changed=CARGOHOLD_PANEL_DIR");
    let own = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let source = own.join("../../packages/panel");
    let mut files = Vec::new();
    for entry in fs::read_dir(fs::canonicalize(source)?)? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if is_source(&name) {
            println!("cargo::rerun-if-changed={}", path.display());
            add(&path, &name, &mut files)?;
        }
    }
    write("source.rs", files)?;

    let mut files = Vec::new();
    if let Some(built) = env::var_os("CARGOHOLD_PANEL_DIR") {
        println!("cargo::rerun-if-changed={}", Path::new(&built).display());
        add(&fs::canonicalize(built)?, "", &mut files)?;
    }
    write("built.rs", files)
}
