use std::{collections::HashMap, env, fs, path::Path};

use bytes::Bytes;
use cargohold_contracts::{File, Result};

const TYPES: [(&str, &str); 10] = [
    ("css", "text/css; charset=utf-8"),
    ("html", "text/html; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("json", "application/json"),
    ("map", "application/json"),
    ("png", "image/png"),
    ("svg", "image/svg+xml"),
    ("ttf", "font/ttf"),
    ("woff", "font/woff"),
    ("woff2", "font/woff2"),
];

const EMBEDDED: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/files.rs"));

#[derive(Default)]
pub struct PanelFiles(HashMap<String, File>);

impl PanelFiles {
    pub fn from_env() -> Result<Self> {
        match env::var_os("CARGOHOLD_PANEL_DIR") {
            Some(dir) => Self::from_dir(dir),
            None => Ok(Self::embedded()),
        }
    }

    pub fn embedded() -> Self {
        let files = EMBEDDED.iter().map(|(name, data)| {
            let name = (*name).to_owned();
            (name.clone(), file(name, Bytes::from_static(data)))
        });
        Self(files.collect())
    }

    pub fn from_dir(dir: impl AsRef<Path>) -> Result<Self> {
        let mut files = Self::default();
        files.add_dir(dir.as_ref(), "")?;
        Ok(files)
    }

    fn add_dir(&mut self, dir: &Path, prefix: &str) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.file_type()?.is_dir() {
                self.add_dir(&entry.path(), &format!("{name}/"))?;
            } else {
                let data = fs::read(entry.path())?;
                self.0.insert(name.clone(), file(name, data.into()));
            }
        }
        Ok(())
    }

    pub(crate) fn get(&self, path: &str) -> Option<File> {
        self.0.get(path).cloned()
    }
}

fn file(name: String, data: Bytes) -> File {
    let plain = name.trim_end_matches(".br").trim_end_matches(".gz");
    let ending = plain.rsplit_once('.').map_or("", |(_, ending)| ending);
    let mimetype = TYPES.iter().find(|(known, _)| *known == ending);
    File {
        mimetype: mimetype
            .map_or("application/octet-stream", |(_, mimetype)| mimetype)
            .into(),
        size: data.len() as u64,
        data,
        name,
        temp_file_path: None,
        upload_reference: None,
    }
}
