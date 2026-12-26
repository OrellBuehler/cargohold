use std::sync::Arc;

use cargohold_contracts::{Config, Result, StorageAdapter};
use cargohold_files::{CloudCollection, CloudStorage};
use indexmap::IndexMap;

use super::{Acl, GcsConfig, adapter::GcsAdapter, bucket::Bucket};
use crate::ClientUploads;

#[derive(Clone)]
pub struct GcsStorage {
    pub acl: Option<Acl>,
    pub bucket: String,
    pub client_uploads: ClientUploads,
    pub collections: IndexMap<String, CloudCollection>,
    pub config: GcsConfig,
    pub is_enabled: bool,
    pub uses_composite_prefixes: bool,
}

impl GcsStorage {
    pub fn new(bucket: impl Into<String>) -> Self {
        Self {
            acl: None,
            bucket: bucket.into(),
            client_uploads: ClientUploads::default(),
            collections: IndexMap::new(),
            config: GcsConfig::default(),
            is_enabled: true,
            uses_composite_prefixes: false,
        }
    }

    pub fn acl(mut self, acl: Acl) -> Self {
        self.acl = Some(acl);
        self
    }

    pub fn config(mut self, config: GcsConfig) -> Self {
        self.config = config;
        self
    }
}

storage_options!(GcsStorage, CloudCollection);

impl StorageAdapter for GcsStorage {
    fn name(&self) -> &str {
        "gcs"
    }

    fn init(&self, config: Config) -> Result<Config> {
        let adapter = Arc::new(GcsAdapter {
            acl: self.acl,
            bucket: Arc::new(Bucket::new(self.bucket.clone(), self.config.clone())),
            client_uploads: self.client_uploads.clone(),
        });
        let mut storage = CloudStorage::new()
            .enabled(self.is_enabled)
            .use_composite_prefixes(self.uses_composite_prefixes);
        for (slug, collection) in &self.collections {
            let mut options = collection.clone();
            options.adapter = self.is_enabled.then(|| adapter.clone() as _);
            storage = storage.collection(slug, options);
        }
        storage.apply(config)
    }
}
