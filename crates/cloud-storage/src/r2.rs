use std::sync::Arc;

use cargohold_contracts::{Config, Result, StorageAdapter};
use cargohold_files::{CloudCollection, CloudStorage};
use indexmap::IndexMap;

use crate::{
    ClientUploads,
    s3::{Credentials, S3Adapter, S3Config},
};

#[derive(Clone)]
pub struct R2Storage {
    pub bucket: String,
    pub client_uploads: ClientUploads,
    pub collections: IndexMap<String, CloudCollection>,
    pub config: S3Config,
    pub is_enabled: bool,
    pub uses_composite_prefixes: bool,
}

impl R2Storage {
    pub fn new(
        bucket: impl Into<String>,
        account_id: impl AsRef<str>,
        credentials: Credentials,
    ) -> Self {
        let account = account_id.as_ref();
        let config = S3Config::new()
            .credentials(credentials)
            .endpoint(format!("https://{account}.r2.cloudflarestorage.com"))
            .force_path_style(true)
            .region("auto");
        Self {
            bucket: bucket.into(),
            client_uploads: ClientUploads::default(),
            collections: IndexMap::new(),
            config,
            is_enabled: true,
            uses_composite_prefixes: false,
        }
    }

    pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.config = self.config.endpoint(endpoint);
        self
    }
}

storage_options!(R2Storage, CloudCollection);

impl StorageAdapter for R2Storage {
    fn name(&self) -> &str {
        "r2"
    }

    fn init(&self, config: Config) -> Result<Config> {
        let adapter = Arc::new(S3Adapter {
            client_uploads: self.client_uploads.clone(),
            has_public_address: false,
            name: "r2",
            ..S3Adapter::new(&self.bucket, &self.config)
        });
        CloudStorage::new()
            .enabled(self.is_enabled)
            .use_composite_prefixes(self.uses_composite_prefixes)
            .collections_with(&self.collections, adapter)
            .apply(config)
    }
}

#[cfg(test)]
mod tests {
    use cargohold::{Collection, Create, File, LocalApi, Memory, Upload, document};
    use http::StatusCode;
    use url::Url;

    use super::*;
    use crate::service::{Site, reply, serve};

    fn config(storage: R2Storage) -> Config {
        let storage = storage.collection("media", CloudCollection::new().prefix("media"));
        Config::new("secret", Memory)
            .collection(Collection::new("media").upload(Upload::new()))
            .storage([storage.client_uploads(true)])
    }

    fn storage() -> R2Storage {
        R2Storage::new("files", "account", Credentials::new("id", "secret"))
    }

    #[tokio::test]
    async fn browsers_send_files_straight_to_the_bucket() {
        let site = Site::start(config(storage())).await;
        let (status, body) = site.ask("media", "a.png", "").await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["type"], "http");
        let url = Url::parse(body["request"]["url"].as_str().unwrap()).unwrap();
        assert_eq!(url.host_str(), Some("account.r2.cloudflarestorage.com"));
        assert!(url.path().starts_with("/files/media/") && url.path().ends_with("/a.png"));
        assert!(url.query().unwrap().contains("%2Fauto%2Fs3%2Faws4_request"));
        let media = site.cms.collection("media").unwrap();
        let adapter = media.upload.get().unwrap().adapter.as_deref();
        assert_eq!(adapter, Some("r2"));
    }

    #[tokio::test]
    async fn files_of_documents_are_stored_in_the_bucket() {
        let (address, requests) = serve(|_| reply(200, &[], "")).await;
        let site = Site::start(config(storage().endpoint(address))).await;
        let file = File {
            data: "text".into(),
            mimetype: "text/plain".into(),
            name: "a.txt".into(),
            size: 4,
            ..File::default()
        };
        let create = Create::new("media", document! {}).file(file);
        let doc = site.cms.create(create.override_access(true)).await.unwrap();
        let key = doc["_objectKey"].as_str().unwrap();
        let path = format!("PUT /files/media/{key}/a.txt");
        assert_eq!(requests.take(), [path]);
    }
}
