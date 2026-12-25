use cargohold_contracts::{Error, Function, IntoFunction, Req, Result};

#[derive(Clone, Debug)]
pub struct ClientUpload {
    pub collection: String,
    pub req: Req,
}

#[derive(Clone, Default)]
pub struct ClientUploads {
    pub access: Option<Function<ClientUpload, bool>>,
    pub is_enabled: bool,
}

impl ClientUploads {
    pub fn new() -> Self {
        true.into()
    }

    pub fn access<M>(mut self, access: impl IntoFunction<ClientUpload, bool, M>) -> Self {
        self.access = Some(access.into_function());
        self
    }

    pub(crate) async fn check(&self, req: &Req, collection: &str) -> Result<()> {
        let is_allowed = match &self.access {
            Some(access) => {
                let upload = ClientUpload {
                    collection: collection.into(),
                    req: req.clone(),
                };
                access.call(upload).await?
            }
            None => req.user.is_some(),
        };
        match is_allowed {
            true => Ok(()),
            false => Err(Error::forbidden(&req.i18n)),
        }
    }
}

impl From<bool> for ClientUploads {
    fn from(is_enabled: bool) -> Self {
        Self {
            access: None,
            is_enabled,
        }
    }
}
