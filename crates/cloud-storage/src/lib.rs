#[macro_use]
mod options;

mod access;
mod answer;
pub mod azure;
mod canonical;
mod content;
pub mod gcs;
pub mod s3;
#[cfg(test)]
mod service;
mod xml;

pub use access::{ClientUpload, ClientUploads};
pub use azure::AzureStorage;
pub use gcs::GcsStorage;
pub use s3::S3Storage;
