use std::sync::Arc;

use cargohold_contracts::{Config, Result, Secret, StorageAdapter};
use cargohold_files::{CloudCollection, CloudStorage};
use indexmap::IndexMap;

use super::{ContainerAccess, adapter::AzureAdapter, container::Container};
use crate::ClientUploads;

#[derive(Clone)]
pub struct AzureStorage {
    pub allow_container_create: bool,
    pub base_url: String,
    pub client_uploads: ClientUploads,
    pub collections: IndexMap<String, CloudCollection>,
    pub connection_string: Secret,
    pub container: String,
    pub container_access: ContainerAccess,
    pub is_enabled: bool,
    pub uses_composite_prefixes: bool,
}

impl AzureStorage {
    pub fn new(
        container: impl Into<String>,
        base_url: impl Into<String>,
        connection_string: impl Into<Secret>,
    ) -> Self {
        Self {
            allow_container_create: false,
            base_url: base_url.into(),
            client_uploads: ClientUploads::default(),
            collections: IndexMap::new(),
            connection_string: connection_string.into(),
            container: container.into(),
            container_access: ContainerAccess::default(),
            is_enabled: true,
            uses_composite_prefixes: false,
        }
    }

    pub fn allow_container_create(mut self, allow: bool) -> Self {
        self.allow_container_create = allow;
        self
    }

    pub fn container_access(mut self, access: ContainerAccess) -> Self {
        self.container_access = access;
        self
    }
}

storage_options!(AzureStorage, CloudCollection);

impl StorageAdapter for AzureStorage {
    fn name(&self) -> &str {
        "azure"
    }

    fn init(&self, config: Config) -> Result<Config> {
        let connection = self.connection_string.0.clone();
        let adapter = Arc::new(AzureAdapter {
            base_url: self.base_url.clone(),
            client_uploads: self.client_uploads.clone(),
            container: Arc::new(Container::new(self.container.clone(), connection)),
            new_container: self.allow_container_create.then_some(self.container_access),
        });
        CloudStorage::new()
            .enabled(self.is_enabled)
            .use_composite_prefixes(self.uses_composite_prefixes)
            .collections_with(&self.collections, adapter)
            .apply(config)
    }
}
