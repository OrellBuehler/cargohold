use cargohold_contracts::{
    Error, Function, IntoFunction, Req, Result, UploadRequest, Value, document, json,
};
use cargohold_files::Reserved;
use url::Url;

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

pub fn http_instructions(
    upload: &UploadRequest,
    reserved: &Reserved,
    url: &Url,
    only_new: (&str, &str),
) -> Value {
    let mut headers = document! {
        "Content-Length": upload.filesize.to_string(),
        "Content-Type": upload.mime_type.as_str(),
    };
    headers.insert(only_new.0.into(), only_new.1.into());
    json!({
        "type": "http",
        "file": {
            "filename": reserved.filename.as_str(),
            "mimeType": upload.mime_type.as_str(),
            "size": upload.filesize,
            "uploadReference": reserved.upload_reference,
        },
        "request": { "headers": headers, "method": "PUT", "url": url.as_str() },
    })
}
