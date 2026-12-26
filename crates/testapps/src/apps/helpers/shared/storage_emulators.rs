use std::env;

use cargohold::storage::{
    GcsStorage, S3Storage,
    gcs::GcsConfig,
    s3::{Credentials, S3Config},
};

fn variable(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.into())
}

pub fn s3_config() -> S3Config {
    let id = variable("S3_ACCESS_KEY_ID", "payloadAccessKey");
    let secret = variable("S3_SECRET_ACCESS_KEY", "alwiejglaiwhewlihgawe");
    S3Config::new()
        .credentials(Credentials::new(id, secret))
        .endpoint(variable("S3_ENDPOINT", "http://localhost:4566"))
        .force_path_style(variable("S3_FORCE_PATH_STYLE", "true") == "true")
        .region(variable("S3_REGION", "us-east-1"))
}

pub fn s3_storage() -> S3Storage {
    S3Storage::new(variable("S3_BUCKET", "payload-bucket")).config(s3_config())
}

pub fn gcs_storage() -> GcsStorage {
    let endpoint = variable("GCS_ENDPOINT", "http://localhost:4443");
    GcsStorage::new(variable("GCS_BUCKET", "payload-bucket"))
        .config(GcsConfig::new().api_endpoint(endpoint))
}
