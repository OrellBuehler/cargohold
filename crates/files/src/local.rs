use std::{
    collections::BTreeSet,
    fs, io,
    path::{Component, Path, PathBuf},
};

use bytes::Bytes;
use cargohold_contracts::{Error, File, Req, Result, Upload};
use http::StatusCode;
use tracing::error;

use crate::{
    content::{Content, blocking, temp_path},
    detect::detect,
};

#[derive(Clone, Debug)]
pub enum Source {
    Bytes(Bytes),
    Path(PathBuf),
}

pub fn directory(upload: &Upload) -> Result<PathBuf> {
    let directory = upload.static_dir.as_deref().filter(|path| !path.is_empty());
    let directory = directory
        .ok_or_else(|| Error::internal("No folder is configured for the files of an upload."))?;
    Ok(std::path::absolute(directory)?)
}

pub fn path_in(directory: &Path, key: &str) -> Result<PathBuf> {
    let mut path = directory.to_path_buf();
    for component in Path::new(key).components() {
        match component {
            Component::Normal(name) => path.push(name),
            Component::CurDir => {}
            _ => return Err(Error::api("Invalid filename.", StatusCode::BAD_REQUEST)),
        }
    }
    if path == directory {
        return Err(Error::api("Invalid filename.", StatusCode::BAD_REQUEST));
    }
    Ok(path)
}

fn check_parent(directory: &Path, path: &Path) -> Result<()> {
    let parent = path.parent().unwrap_or(directory);
    if fs::canonicalize(parent)?.starts_with(fs::canonicalize(directory)?) {
        return Ok(());
    }
    Err(Error::api("Invalid filename.", StatusCode::BAD_REQUEST))
}

pub fn create(directory: &Path, key: &str, source: &Source) -> Result<()> {
    let path = path_in(directory, key)?;
    check_parent(directory, &path)?;
    let mut file = fs::File::create_new(&path)?;
    let copied = match source {
        Source::Bytes(bytes) => io::copy(&mut &bytes[..], &mut file),
        Source::Path(from) => {
            fs::File::open(from).and_then(|mut from| io::copy(&mut from, &mut file))
        }
    };
    if copied.is_err() {
        let _ = fs::remove_file(&path);
    }
    copied?;
    Ok(())
}

pub fn remove(directory: &Path, key: &str) -> Result<()> {
    let path = path_in(directory, key)?;
    if !fs::exists(&path)? {
        return Ok(());
    }
    check_parent(directory, &path)?;
    match fs::remove_file(&path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

pub async fn file_at(path: impl Into<PathBuf>) -> Result<File> {
    let path = path.into();
    blocking(move || {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let data = Bytes::from(fs::read(&path)?);
        let is_svg = path.extension().is_some_and(|extension| extension == "svg");
        let mime_type = match detect(&Content::Bytes(data.clone()))? {
            Some(file_type) => file_type.mime_type,
            None if is_svg => "image/svg+xml",
            None => "",
        };
        Ok(File {
            name: name.into_owned(),
            mimetype: mime_type.into(),
            size: data.len() as u64,
            data,
            ..File::default()
        })
    })
    .await
}

pub async fn remove_temp_files(req: &Req, file: Option<&File>) {
    let given = req.file.as_deref().into_iter().chain(file);
    let paths: BTreeSet<_> = given
        .chain(req.files.values().flatten())
        .filter(|file| req.cms.config.upload.use_temp_files || file.upload_reference.is_some())
        .filter_map(temp_path)
        .collect();
    for path in paths {
        if let Err(cause) = tokio::fs::remove_file(path).await {
            error!("Failed to remove a temporary file: {cause}");
        }
    }
}
