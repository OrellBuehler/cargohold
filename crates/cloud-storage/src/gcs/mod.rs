mod adapter;
mod bucket;
mod credentials;
mod segments;
mod storage;
#[cfg(test)]
mod tests;

pub use credentials::{CredentialSource, ServiceAccount};
pub use storage::GcsStorage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acl {
    Private,
    Public,
}

#[derive(Clone, Default)]
pub struct GcsConfig {
    pub api_endpoint: Option<String>,
    pub credentials: CredentialSource,
}

impl GcsConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn api_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.api_endpoint = Some(endpoint.into());
        self
    }

    pub fn credentials(mut self, account: ServiceAccount) -> Self {
        self.credentials = CredentialSource::Fixed(account);
        self
    }

    pub fn key_file(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.credentials = CredentialSource::File(path.into());
        self
    }
}
