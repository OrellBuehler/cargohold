use std::{
    fs,
    io::{self, ErrorKind, Write},
    time::UNIX_EPOCH,
};

use bytes::Bytes;
use cargohold_contracts::{Error, Result};
use serde_json::{Value, json};

use crate::{Content, Js, Prop, WithParts, path::text_of};

pub struct Stats {
    pub is_directory: bool,
    pub is_file: bool,
    pub mtime_ms: f64,
    pub size: f64,
}

fn failed(error: io::Error, step: &str, places: &str) -> Error {
    let (code, reason) = match error.kind() {
        ErrorKind::NotFound => ("ENOENT", "no such file or directory"),
        ErrorKind::PermissionDenied => ("EACCES", "permission denied"),
        ErrorKind::AlreadyExists => ("EEXIST", "file already exists"),
        ErrorKind::IsADirectory => ("EISDIR", "illegal operation on a directory"),
        ErrorKind::NotADirectory => ("ENOTDIR", "not a directory"),
        ErrorKind::DirectoryNotEmpty => ("ENOTEMPTY", "directory not empty"),
        _ => ("EIO", "i/o error"),
    };
    Error::internal(format!("{code}: {reason}, {step} {places}").trim_end())
        .with_name("Error")
        .with_parts(json!({ "code": code, "syscall": step }))
}

fn done<T>(result: io::Result<T>, step: &str, path: &str) -> Result<T> {
    result.map_err(|error| failed(error, step, &format!("'{path}'")))
}

async fn later<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    let done = tokio::task::spawn_blocking(work).await;
    done.map_err(|error| Error::internal(error.to_string()))?
}

pub fn exists_sync(path: impl Js) -> bool {
    text_of(path, "path").is_ok_and(|path| fs::exists(path).unwrap_or_default())
}

pub fn read_file_sync(path: impl Js) -> Result<Bytes> {
    let path = text_of(path, "path")?;
    let content = fs::read(&path).map_err(|error| match error.kind() {
        ErrorKind::IsADirectory => failed(error, "read", ""),
        _ => failed(error, "open", &format!("'{path}'")),
    });
    content.map(Bytes::from)
}

pub async fn read_file(path: impl Js) -> Result<Bytes> {
    let path = text_of(path, "path")?;
    later(move || read_file_sync(path)).await
}

pub fn write_file_sync(path: impl Js, content: impl Content) -> Result<()> {
    let path = text_of(path, "path")?;
    done(fs::write(&path, content.content()), "open", &path)
}

pub async fn write_file(path: impl Js, content: impl Content) -> Result<()> {
    let path = text_of(path, "path")?;
    let content = Bytes::from(content.content().into_owned());
    later(move || write_file_sync(path, content)).await
}

pub fn append_file_sync(path: impl Js, content: impl Content) -> Result<()> {
    let path = text_of(path, "path")?;
    let file = fs::OpenOptions::new().append(true).create(true).open(&path);
    let written = file.and_then(|mut file| file.write_all(&content.content()));
    done(written, "open", &path)
}

pub async fn append_file(path: impl Js, content: impl Content) -> Result<()> {
    let path = text_of(path, "path")?;
    let content = Bytes::from(content.content().into_owned());
    later(move || append_file_sync(path, content)).await
}

pub fn access_sync(path: impl Js) -> Result<()> {
    let path = text_of(path, "path")?;
    done(fs::metadata(&path).map(|_| ()), "access", &path)
}

pub async fn access(path: impl Js) -> Result<()> {
    let path = text_of(path, "path")?;
    later(move || access_sync(path)).await
}

pub fn stat_sync(path: impl Js) -> Result<Stats> {
    let path = text_of(path, "path")?;
    let own = done(fs::metadata(&path), "stat", &path)?;
    let changed = own.modified().ok();
    let since = changed.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
    Ok(Stats {
        is_directory: own.is_dir(),
        is_file: own.is_file(),
        mtime_ms: since.map_or(0.0, |time| time.as_secs_f64() * 1000.0),
        size: own.len() as f64,
    })
}

pub async fn stat(path: impl Js) -> Result<Stats> {
    let path = text_of(path, "path")?;
    later(move || stat_sync(path)).await
}

pub fn readdir_sync(path: impl Js) -> Result<Value> {
    let path = text_of(path, "path")?;
    let names = fs::read_dir(&path).and_then(|entries| {
        let name = |entry: io::Result<fs::DirEntry>| {
            entry.map(|entry| entry.file_name().to_string_lossy().into_owned())
        };
        entries.map(name).collect::<io::Result<Vec<_>>>()
    });
    let mut names = done(names, "scandir", &path)?;
    names.sort();
    Ok(names.into())
}

pub async fn readdir(path: impl Js) -> Result<Value> {
    let path = text_of(path, "path")?;
    later(move || readdir_sync(path)).await
}

pub fn mkdir_sync(path: impl Js, is_recursive: bool) -> Result<()> {
    let path = text_of(path, "path")?;
    let made = fs::DirBuilder::new().recursive(is_recursive).create(&path);
    done(made, "mkdir", &path)
}

pub async fn mkdir(path: impl Js, is_recursive: bool) -> Result<()> {
    let path = text_of(path, "path")?;
    later(move || mkdir_sync(path, is_recursive)).await
}

pub fn unlink_sync(path: impl Js) -> Result<()> {
    let path = text_of(path, "path")?;
    done(fs::remove_file(&path), "unlink", &path)
}

pub async fn unlink(path: impl Js) -> Result<()> {
    let path = text_of(path, "path")?;
    later(move || unlink_sync(path)).await
}

pub fn rmdir_sync(path: impl Js) -> Result<()> {
    let path = text_of(path, "path")?;
    done(fs::remove_dir(&path), "rmdir", &path)
}

pub async fn rmdir(path: impl Js) -> Result<()> {
    let path = text_of(path, "path")?;
    later(move || rmdir_sync(path)).await
}

pub fn rm_sync(path: impl Js, options: Value) -> Result<()> {
    let path = text_of(path, "path")?;
    let own = match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == ErrorKind::NotFound && options.prop("force").is_truthy() => {
            return Ok(());
        }
        own => done(own, "lstat", &path)?,
    };
    let removed = match own.is_dir() {
        true if options.prop("recursive").is_truthy() => fs::remove_dir_all(&path),
        true => {
            return Err(Error::internal(format!(
                "Path is a directory: rm returned EISDIR (is a directory) {path}"
            ))
            .with_name("SystemError")
            .with_parts(json!({ "code": "ERR_FS_EISDIR", "syscall": "rm" })));
        }
        false => fs::remove_file(&path),
    };
    done(removed, "rm", &path)
}

pub async fn rm(path: impl Js, options: Value) -> Result<()> {
    let path = text_of(path, "path")?;
    later(move || rm_sync(path, options)).await
}

pub fn copy_file_sync(from: impl Js, to: impl Js) -> Result<()> {
    let (from, to) = (text_of(from, "src")?, text_of(to, "dest")?);
    let copied = fs::copy(&from, &to).map(|_| ());
    copied.map_err(|error| failed(error, "copyfile", &format!("'{from}' -> '{to}'")))
}

pub async fn copy_file(from: impl Js, to: impl Js) -> Result<()> {
    let (from, to) = (text_of(from, "src")?, text_of(to, "dest")?);
    later(move || copy_file_sync(from, to)).await
}

pub fn rename_sync(from: impl Js, to: impl Js) -> Result<()> {
    let (from, to) = (text_of(from, "oldPath")?, text_of(to, "newPath")?);
    fs::rename(&from, &to).map_err(|error| failed(error, "rename", &format!("'{from}' -> '{to}'")))
}

pub async fn rename(from: impl Js, to: impl Js) -> Result<()> {
    let (from, to) = (text_of(from, "oldPath")?, text_of(to, "newPath")?);
    later(move || rename_sync(from, to)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ErrorPart;

    #[tokio::test]
    async fn files_are_read_and_written_like_in_node() {
        let folder = std::env::temp_dir().join(format!("cargohold-js-{}", std::process::id()));
        let folder = folder.to_string_lossy().into_owned();
        let file = format!("{folder}/b/one.txt");
        let error = read_file(&file).await.unwrap_err();
        assert_eq!(
            error.message,
            format!("ENOENT: no such file or directory, open '{file}'")
        );
        assert_eq!(error.part("code"), Some("ENOENT".into()));
        let error = read_file(std::env::temp_dir().to_string_lossy().into_owned());
        assert_eq!(
            error.await.unwrap_err().message,
            "EISDIR: illegal operation on a directory, read"
        );
        assert!(!exists_sync(&file) && access(&file).await.is_err());
        assert!(mkdir(format!("{folder}/b"), false).await.is_err());
        mkdir(format!("{folder}/b"), true).await.unwrap();
        write_file(&file, "a").await.unwrap();
        append_file(&file, Bytes::from("b")).await.unwrap();
        assert_eq!(read_file_sync(&file).unwrap(), "ab");
        copy_file(&file, format!("{folder}/b/a.txt")).await.unwrap();
        rename(&file, format!("{folder}/b/c.txt")).await.unwrap();
        assert_eq!(
            readdir(format!("{folder}/b")).await.unwrap(),
            json!(["a.txt", "c.txt"])
        );
        let own = stat(format!("{folder}/b/c.txt")).await.unwrap();
        assert!(own.is_file && !own.is_directory && own.size == 2.0 && own.mtime_ms > 1e12);
        unlink(format!("{folder}/b/c.txt")).await.unwrap();
        let error = rmdir(format!("{folder}/b")).await.unwrap_err();
        assert_eq!(error.part("code"), Some("ENOTEMPTY".into()));
        let error = rm(&folder, Value::Null).await.unwrap_err();
        assert_eq!(error.part("code"), Some("ERR_FS_EISDIR".into()));
        rm(&folder, json!({ "recursive": true })).await.unwrap();
        assert!(rm(&folder, Value::Null).await.is_err());
        rm(&folder, json!({ "force": true })).await.unwrap();
        assert!(read_file(1).await.is_err());
    }
}
