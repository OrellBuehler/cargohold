use std::{
    borrow::Cow,
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::Path,
};

use bytes::Bytes;
use cargohold_contracts::{File, Result};

pub enum Content {
    Bytes(Bytes),
    File(fs::File, u64),
}

impl From<Bytes> for Content {
    fn from(bytes: Bytes) -> Self {
        Self::Bytes(bytes)
    }
}

impl Content {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = fs::File::open(path)?;
        let size = file.metadata()?.len();
        Ok(Self::File(file, size))
    }

    pub fn of(file: &File) -> io::Result<Self> {
        match temp_path(file) {
            Some(path) if file.data.is_empty() => Self::open(path),
            _ => Ok(file.data.clone().into()),
        }
    }

    pub fn size(&self) -> u64 {
        match self {
            Self::Bytes(bytes) => bytes.len() as u64,
            Self::File(_, size) => *size,
        }
    }

    pub fn read(&self, start: u64, length: usize) -> io::Result<Cow<'_, [u8]>> {
        match self {
            Self::Bytes(bytes) => {
                let start = usize::try_from(start)
                    .unwrap_or(usize::MAX)
                    .min(bytes.len());
                let end = start.saturating_add(length).min(bytes.len());
                Ok(bytes[start..end].into())
            }
            Self::File(file, _) => {
                let mut file = file;
                let mut read = Vec::new();
                file.seek(SeekFrom::Start(start))?;
                file.take(length as u64).read_to_end(&mut read)?;
                Ok(read.into())
            }
        }
    }
}

pub fn temp_path(file: &File) -> Option<&Path> {
    let path = file.temp_file_path.as_deref();
    path.filter(|path| !path.as_os_str().is_empty())
}

pub fn is_complete(file: &File) -> bool {
    temp_path(file).is_some() && file.data.is_empty() || file.data.len() as u64 == file.size
}

pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work).await?
}
