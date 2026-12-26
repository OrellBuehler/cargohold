use std::path::PathBuf;

use cargohold_contracts::{Error, FileContent, FileStorage, Req, Result, SanitizedCollection};
use http::StatusCode;
use tokio::runtime::Handle;
use tracing::error;

use crate::{
    cleanup::after_request,
    content::blocking,
    local::{create, directory, path_in, remove},
    replace::local_upload,
};

#[derive(Clone)]
pub enum Store {
    Local(PathBuf),
    Remote { files: FileStorage, req: Req },
}

impl Store {
    pub fn of(req: &Req, collection: &SanitizedCollection) -> Result<Option<Self>> {
        let upload = collection.upload.get();
        if let Some(files) = upload.and_then(|upload| upload.file_store.clone()) {
            let req = after_request(req);
            return Ok(Some(Self::Remote { files, req }));
        }
        let directory = local_upload(collection).map(directory).transpose()?;
        Ok(directory.map(Self::Local))
    }

    pub async fn copy(&self, from: &str, to: &str) -> Result<()> {
        match self {
            Self::Local(directory) => {
                let directory = directory.clone();
                let (from, to) = (from.to_owned(), to.to_owned());
                let copy = move || {
                    let from = path_in(&directory, &from)?;
                    create(&directory, &to, &FileContent::Path(from))
                };
                blocking(copy).await
            }
            Self::Remote { files, req } => files.copy(req, from, to).await,
        }
    }

    pub async fn remove(&self, key: &str) -> Result<()> {
        match self {
            Self::Local(directory) => {
                let (directory, key) = (directory.clone(), key.to_owned());
                blocking(move || remove(&directory, &key)).await
            }
            Self::Remote { files, req } => files.delete(req, key).await,
        }
    }

    pub async fn remove_all(&self, keys: &[String]) {
        for key in keys {
            if let Err(cause) = self.remove(key).await {
                error!("Failed to delete the unused file {key}: {cause}");
            }
        }
    }
}

pub struct NewFiles {
    pub has_metadata: bool,
    pub keys: Vec<String>,
    pub store: Store,
}

impl NewFiles {
    pub fn new(store: Store) -> Self {
        Self {
            has_metadata: false,
            keys: Vec::new(),
            store,
        }
    }

    pub async fn copy(&mut self, from: &str, to: String) -> Result<()> {
        self.store.copy(from, &to).await?;
        self.keys.push(to);
        Ok(())
    }

    pub fn keep(mut self) -> Vec<String> {
        std::mem::take(&mut self.keys)
    }
}

impl Drop for NewFiles {
    fn drop(&mut self) {
        let keys = std::mem::take(&mut self.keys);
        if keys.is_empty() {
            return;
        }
        match &self.store {
            Store::Local(directory) => {
                for key in &keys {
                    if let Err(cause) = remove(directory, key) {
                        error!("Failed to remove the new file {key}: {cause}");
                    }
                }
            }
            store => {
                let store = store.clone();
                if let Ok(runtime) = Handle::try_current() {
                    runtime.spawn(async move { store.remove_all(&keys).await });
                }
            }
        }
    }
}

pub fn is_taken(error: &Error) -> bool {
    let source = error.source.as_ref();
    let source = source.and_then(|source| source.downcast_ref::<std::io::Error>());
    source.is_some_and(|error| error.kind() == std::io::ErrorKind::AlreadyExists)
        || [StatusCode::CONFLICT, StatusCode::PRECONDITION_FAILED].contains(&error.status)
}
