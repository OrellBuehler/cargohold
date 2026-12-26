use std::env;

use base64::{Engine, prelude::BASE64_STANDARD};
use cargohold::storage::{
    AzureStorage, GcsStorage, R2Storage, S3Storage, VercelBlobStorage,
    gcs::{GcsConfig, ServiceAccount},
    s3::{Credentials, S3Config},
};
use graviola::signing::rsa::{KeySize, SigningKey};

const AZURE_ACCOUNT: &str = "http://localhost:10000/devstoreaccount1";
const AZURE_CONNECTION: &str = "DefaultEndpointsProtocol=http;AccountName=devstoreaccount1;\
    AccountKey=Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/\
    K1SZFPTOtr/KBHBeksoGMGw==;BlobEndpoint=http://localhost:10000/devstoreaccount1";

fn variable(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.into())
}

fn s3_credentials() -> Credentials {
    let id = variable("S3_ACCESS_KEY_ID", "payloadAccessKey");
    let secret = variable("S3_SECRET_ACCESS_KEY", "alwiejglaiwhewlihgawe");
    Credentials::new(id, secret)
}

pub fn s3_config() -> S3Config {
    S3Config::new()
        .credentials(s3_credentials())
        .endpoint(variable("S3_ENDPOINT", "http://localhost:4566"))
        .force_path_style(variable("S3_FORCE_PATH_STYLE", "true") == "true")
        .region(variable("S3_REGION", "us-east-1"))
}

pub fn s3_storage() -> S3Storage {
    S3Storage::new(variable("S3_BUCKET", "payload-bucket")).config(s3_config())
}

pub fn r2_storage() -> R2Storage {
    R2Storage::new("payload-bucket", "account", s3_credentials())
        .endpoint(variable("S3_ENDPOINT", "http://localhost:4566"))
}

fn gcs_config() -> GcsConfig {
    GcsConfig::new().api_endpoint(variable("GCS_ENDPOINT", "http://localhost:4443"))
}

pub fn gcs_storage() -> GcsStorage {
    GcsStorage::new(variable("GCS_BUCKET", "payload-bucket")).config(gcs_config())
}

fn private_key() -> Result<String, graviola::Error> {
    let mut data = vec![0; 4096];
    let data = SigningKey::generate(KeySize::Rsa2048)?.to_pkcs8_der(&mut data)?;
    let data = BASE64_STANDARD.encode(data);
    Ok(format!(
        "-----BEGIN PRIVATE KEY-----\n{data}\n-----END PRIVATE KEY-----\n"
    ))
}

pub fn signing_gcs_storage(bucket: &str) -> GcsStorage {
    let email = "payload-test@test.iam.gserviceaccount.com";
    let key = private_key().unwrap_or_default();
    let account = ServiceAccount::new(email, key);
    GcsStorage::new(bucket).config(gcs_config().credentials(account))
}

pub fn azure_storage_in(container: impl Into<String>) -> AzureStorage {
    let url = variable("AZURE_STORAGE_ACCOUNT_BASEURL", AZURE_ACCOUNT);
    let connection = variable("AZURE_STORAGE_CONNECTION_STRING", AZURE_CONNECTION);
    AzureStorage::new(container, url, connection)
        .allow_container_create(variable("AZURE_STORAGE_ALLOW_CONTAINER_CREATE", "true") == "true")
}

pub fn azure_storage() -> AzureStorage {
    azure_storage_in(variable("AZURE_STORAGE_CONTAINER_NAME", "az-media"))
}

pub fn vercel_blob_storage() -> VercelBlobStorage {
    let token = variable("BLOB_READ_WRITE_TOKEN", "vercel_blob_rw_emulator_test");
    let api = "NEXT_PUBLIC_VERCEL_BLOB_API_URL";
    VercelBlobStorage::new(token)
        .api_url(variable(api, "http://localhost:3100/api/blob"))
        .base_url(variable(
            "STORAGE_VERCEL_BLOB_BASE_URL",
            "http://localhost:3100",
        ))
}
