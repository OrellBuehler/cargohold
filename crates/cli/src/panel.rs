use std::{
    env, fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    process::Command,
};

use cargohold_contracts::{Error, Result};

pub const PANEL_DIR: &str = "CARGOHOLD_PANEL_DIR";
const COMPONENTS: &str = "components.json";
const STYLES: &str = "custom.css";

type Files = &'static [(&'static str, &'static [u8])];

#[derive(Clone, Copy, Debug)]
pub struct Panel {
    pub built: Files,
    pub source: Files,
}

fn unpack(files: Files, folder: &Path) -> Result<()> {
    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }
    for (name, content) in files {
        let path = folder.join(name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, content)?;
    }
    Ok(())
}

pub(crate) fn own_files(panel: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(panel).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name != "node_modules" && name != "dist" {
                own_files(&path, found);
            }
        } else {
            found.push(path);
        }
    }
    found.sort();
}

fn once(folder: &Path, state: impl Hash, work: impl FnOnce() -> Result<()>) -> Result<()> {
    let stamp = &folder.with_extension("stamp");
    let mut hasher = DefaultHasher::new();
    state.hash(&mut hasher);
    let state = format!("{:x}", hasher.finish());
    if folder.exists() && fs::read_to_string(stamp).is_ok_and(|last| last == state) {
        return Ok(());
    }
    if stamp.exists() {
        fs::remove_file(stamp)?;
    }
    work()?;
    fs::write(stamp, state)?;
    Ok(())
}

fn bun(folder: &Path, arguments: &[&str]) -> Result<()> {
    let status = Command::new("bun")
        .args(arguments)
        .current_dir(folder)
        .status()
        .map_err(|error| {
            Error::internal(format!(
                "Building the admin panel needs Bun, see https://bun.sh: {error}"
            ))
        })?;
    if !status.success() {
        return Err(Error::internal("The admin panel was not built."));
    }
    Ok(())
}

impl Panel {
    pub(crate) fn prepare(&self, project: &Path) -> Result<PathBuf> {
        if let Some(folder) = env::var_os(PANEL_DIR) {
            return Ok(folder.into());
        }
        let work = project.join("target/cargohold-panel");
        let out = work.join("dist");
        let own = project.join("panel");
        let has_own = own.join(COMPONENTS).exists();
        if !has_own && !self.built.is_empty() {
            once(&out, self.built, || unpack(self.built, &out))?;
            return Ok(out);
        }

        let source = work.join("source");
        once(&source, self.source, || {
            unpack(self.source, &source)?;
            bun(
                &source,
                &["install", "--frozen-lockfile", "--production", "--silent"],
            )
        })?;
        let mut files = Vec::new();
        own_files(&own, &mut files);
        let contents = files
            .iter()
            .map(|path| Ok((path, fs::read(path)?)))
            .collect::<Result<Vec<_>>>()?;
        once(&out, (self.source, contents), || {
            if own.join("package.json").exists() {
                bun(&own, &["install", "--frozen-lockfile", "--silent"])?;
            }
            let path = |path: PathBuf| path.to_string_lossy().into_owned();
            let out = path(out.clone());
            let components = path(own.join(COMPONENTS));
            let styles = path(own.join(STYLES));
            let mut arguments = vec!["build.ts", "--out", &out];
            if has_own {
                arguments.extend(["--components", &components]);
            }
            if own.join(STYLES).exists() {
                arguments.extend(["--styles", &styles]);
            }
            bun(&source, &arguments)
        })?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL: Panel = Panel {
        built: &[("index.html", b"panel"), ("assets/main.js", b"start()")],
        source: &[],
    };

    #[test]
    fn unpacks_the_default_panel_once() {
        let project = env::temp_dir().join(format!("cargohold-panel-{}", std::process::id()));
        let out = PANEL.prepare(&project).expect("panel");
        assert_eq!(
            fs::read(out.join("assets/main.js")).expect("file"),
            b"start()"
        );

        fs::write(out.join("index.html"), "kept").expect("write");
        PANEL.prepare(&project).expect("panel");
        assert_eq!(fs::read(out.join("index.html")).expect("file"), b"kept");
        fs::remove_dir_all(project).expect("remove");
    }
}
