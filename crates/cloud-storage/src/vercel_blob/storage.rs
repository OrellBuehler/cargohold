use std::{any::Any, env, sync::Arc};

use cargohold_contracts::{Config, Error, Result, StorageAdapter};
use cargohold_files::{Client, CloudCollection, CloudFolder, CloudStorage};
use indexmap::IndexMap;

use super::{adapter::VercelBlobAdapter, overwrite::Source, store::Store, token::store_of};
use crate::ClientUploads;

const API: &str = "https://vercel.com/api/blob";
const YEAR: u64 = 365 * 24 * 60 * 60;

#[derive(Clone)]
pub struct VercelBlobStorage {
    pub api_url: Option<String>,
    pub base_url: Option<String>,
    pub cache_control_max_age: u64,
    pub client_uploads: ClientUploads,
    pub collections: IndexMap<String, CloudCollection>,
    pub is_enabled: bool,
    pub token: Option<String>,
    pub uses_composite_prefixes: bool,
}

fn first_variable(names: &[&str]) -> Option<String> {
    let mut values = names.iter().filter_map(|name| env::var(name).ok());
    values.find(|value| !value.is_empty())
}

impl VercelBlobStorage {
    pub fn new(token: impl Into<Option<String>>) -> Self {
        Self {
            api_url: None,
            base_url: None,
            cache_control_max_age: YEAR,
            client_uploads: ClientUploads::default(),
            collections: IndexMap::new(),
            is_enabled: true,
            token: token.into(),
            uses_composite_prefixes: false,
        }
    }

    pub fn api_url(mut self, url: impl Into<String>) -> Self {
        self.api_url = Some(url.into());
        self
    }

    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = Some(url.into());
        self
    }

    pub fn cache_control_max_age(mut self, seconds: u64) -> Self {
        self.cache_control_max_age = seconds;
        self
    }

    fn active_token(&self) -> Option<&str> {
        let token = self.token.as_deref().filter(|_| self.is_enabled);
        token.filter(|token| !token.is_empty())
    }

    fn sources(&self, config: &Config, store: &str) -> Arc<[Source]> {
        let storages = config.settings.storage.iter();
        let same = storages.filter_map(|storage| {
            let storage = &*storage.0 as &dyn Any;
            let storage = storage.downcast_ref::<Self>()?;
            let other = storage.active_token().and_then(store_of)?;
            (other == store).then_some(storage)
        });
        let sources = same.flat_map(|storage| {
            let is_composite = storage.uses_composite_prefixes;
            let collections = storage.collections.iter();
            collections.map(move |(slug, options)| Source {
                collection: slug.clone(),
                folder: CloudFolder::new(options.prefix.as_str(), is_composite),
            })
        });
        sources.collect()
    }
}

storage_options!(VercelBlobStorage, CloudCollection);

impl StorageAdapter for VercelBlobStorage {
    fn name(&self) -> &str {
        "vercel-blob"
    }

    fn init(&self, config: Config) -> Result<Config> {
        let storage = CloudStorage::new().use_composite_prefixes(self.uses_composite_prefixes);
        let Some(token) = self.active_token() else {
            let mut storage = storage.enabled(false);
            storage.collections = self.collections.clone();
            return storage.apply(config);
        };
        let store = store_of(token).ok_or_else(|| {
            Error::internal(
                "Invalid token format for Vercel Blob adapter. \
                 Should be vercel_blob_rw_<store_id>_<random_string>.",
            )
        })?;
        let api_url = self.api_url.clone();
        let api_url = api_url.or_else(|| {
            first_variable(&["VERCEL_BLOB_API_URL", "NEXT_PUBLIC_VERCEL_BLOB_API_URL"])
        });
        let base_url = self.base_url.clone();
        let base_url = base_url.or_else(|| first_variable(&["STORAGE_VERCEL_BLOB_BASE_URL"]));
        let public = format!("https://{store}.public.blob.vercel-storage.com");
        let adapter = Arc::new(VercelBlobAdapter {
            client_uploads: self.client_uploads.clone(),
            sources: self.sources(&config, &store),
            store: Arc::new(Store {
                api_url: api_url.unwrap_or_else(|| API.into()),
                base_url: base_url.unwrap_or(public),
                client: Arc::new(Client::default()),
                max_age: self.cache_control_max_age,
                token: token.into(),
            }),
        });
        storage
            .collections_with(&self.collections, adapter)
            .apply(config)
    }
}
