use std::sync::Arc;

use cargohold_contracts::{Config, Result, StorageAdapter};
use cargohold_files::CloudStorage;
use indexmap::IndexMap;

use super::{Acl, S3Collection, S3Config, adapter::S3Adapter, bucket::Bucket};
use crate::{ClientUploads, s3::SignedDownloads};

#[derive(Clone)]
pub struct S3Storage {
    pub acl: Option<Acl>,
    pub bucket: String,
    pub client_uploads: ClientUploads,
    pub collections: IndexMap<String, S3Collection>,
    pub config: S3Config,
    pub is_enabled: bool,
    pub signed_downloads: SignedDownloads,
    pub uses_composite_prefixes: bool,
}

impl S3Storage {
    pub fn new(bucket: impl Into<String>) -> Self {
        Self {
            acl: None,
            bucket: bucket.into(),
            client_uploads: ClientUploads::default(),
            collections: IndexMap::new(),
            config: S3Config::default(),
            is_enabled: true,
            signed_downloads: false.into(),
            uses_composite_prefixes: false,
        }
    }

    pub fn acl(mut self, acl: Acl) -> Self {
        self.acl = Some(acl);
        self
    }

    pub fn client_uploads(mut self, uploads: impl Into<ClientUploads>) -> Self {
        self.client_uploads = uploads.into();
        self
    }

    pub fn collection(mut self, slug: impl Into<String>, options: impl Into<S3Collection>) -> Self {
        self.collections.insert(slug.into(), options.into());
        self
    }

    pub fn config(mut self, config: S3Config) -> Self {
        self.config = config;
        self
    }

    pub fn enabled(mut self, is_enabled: bool) -> Self {
        self.is_enabled = is_enabled;
        self
    }

    pub fn signed_downloads(mut self, downloads: impl Into<SignedDownloads>) -> Self {
        self.signed_downloads = downloads.into();
        self
    }

    pub fn use_composite_prefixes(mut self, uses: bool) -> Self {
        self.uses_composite_prefixes = uses;
        self
    }
}

impl StorageAdapter for S3Storage {
    fn name(&self) -> &str {
        "s3"
    }

    fn init(&self, config: Config) -> Result<Config> {
        let bucket = Arc::new(Bucket::new(self.bucket.clone(), self.config.clone()));
        let mut storage = CloudStorage::new()
            .enabled(self.is_enabled)
            .use_composite_prefixes(self.uses_composite_prefixes);
        for (slug, collection) in &self.collections {
            let mut options = collection.options.clone();
            if self.is_enabled {
                let own_downloads = collection.signed_downloads.as_ref();
                options.adapter = Some(Arc::new(S3Adapter {
                    acl: self.acl,
                    bucket: bucket.clone(),
                    client_uploads: self.client_uploads.clone(),
                    downloads: own_downloads.unwrap_or(&self.signed_downloads).clone(),
                }));
            }
            storage = storage.collection(slug, options);
        }
        storage.apply(config)
    }
}
