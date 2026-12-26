use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

const SOURCE: [&str; 8] = [
    "LICENSE-payload.md",
    "build.ts",
    "bun.lock",
    "bunfig.toml",
    "package.json",
    "review.ts",
    "src",
    "tsconfig.json",
];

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
    let packaged = own.join("panel");
    let source = match packaged.is_dir() {
        true => packaged,
        false => own.join("../../packages/panel"),
    };
    let mut files = Vec::new();
    for name in SOURCE {
        let path = source.join(name);
        println!("cargo::rerun-if-changed={}", path.display());
        if path.exists() {
            add(&fs::canonicalize(path)?, name, &mut files)?;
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
