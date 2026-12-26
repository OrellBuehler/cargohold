mod adapter;
mod bucket;
mod copy;
mod credentials;
mod segments;
mod sign;
mod storage;
#[cfg(test)]
mod tests;
mod upload;

use cargohold_contracts::{Function, IntoFunction, Req};
use cargohold_files::CloudCollection;

pub(crate) use adapter::S3Adapter;
pub use credentials::CredentialSource;
pub use sign::Credentials;
pub use storage::S3Storage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acl {
    Private,
    PublicRead,
}

impl Acl {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::PublicRead => "public-read",
        }
    }
}

#[derive(Clone)]
pub struct S3Config {
    pub credentials: CredentialSource,
    pub endpoint: Option<String>,
    pub force_path_style: bool,
    pub region: Option<String>,
}

impl Default for S3Config {
    fn default() -> Self {
        Self {
            credentials: CredentialSource::Environment,
            endpoint: None,
            force_path_style: false,
            region: None,
        }
    }
}

impl S3Config {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn credentials(mut self, credentials: Credentials) -> Self {
        self.credentials = CredentialSource::Fixed(credentials);
        self
    }

    pub fn credential_provider<M>(
        mut self,
        provider: impl IntoFunction<(), Credentials, M>,
    ) -> Self {
        self.credentials = CredentialSource::Function(provider.into_function());
        self
    }

    pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    pub fn force_path_style(mut self, force: bool) -> Self {
        self.force_path_style = force;
        self
    }

    pub fn region(mut self, region: impl Into<String>) -> Self {
        self.region = Some(region.into());
        self
    }
}

#[derive(Clone, Debug)]
pub struct Download {
    pub collection: String,
    pub filename: String,
    pub req: Req,
}

#[derive(Clone)]
pub struct SignedDownloads {
    pub expires_in: u64,
    pub is_enabled: bool,
    pub should_use_signed_url: Option<Function<Download, bool>>,
}

impl SignedDownloads {
    pub fn new() -> Self {
        true.into()
    }

    pub fn expires_in(mut self, seconds: u64) -> Self {
        self.expires_in = seconds;
        self
    }

    pub fn should_use_signed_url<M>(
        mut self,
        decide: impl IntoFunction<Download, bool, M>,
    ) -> Self {
        self.should_use_signed_url = Some(decide.into_function());
        self
    }
}

impl Default for SignedDownloads {
    fn default() -> Self {
        Self::new()
    }
}

impl From<bool> for SignedDownloads {
    fn from(is_enabled: bool) -> Self {
        Self {
            expires_in: 7200,
            is_enabled,
            should_use_signed_url: None,
        }
    }
}

#[derive(Clone, Default)]
pub struct S3Collection {
    pub options: CloudCollection,
    pub signed_downloads: Option<SignedDownloads>,
}

impl S3Collection {
    pub fn signed_downloads(mut self, downloads: impl Into<SignedDownloads>) -> Self {
        self.signed_downloads = Some(downloads.into());
        self
    }
}

impl From<bool> for S3Collection {
    fn from(_: bool) -> Self {
        Self::default()
    }
}

impl From<CloudCollection> for S3Collection {
    fn from(options: CloudCollection) -> Self {
        Self {
            options,
            signed_downloads: Some(false.into()),
        }
    }
}
