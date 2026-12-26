use cargohold_contracts::{Document, Error, Req, Result, Value};
use http::StatusCode;
use serde::{Deserialize, Serialize};

use crate::signed::{now, read_signed, sign};

const DOMAIN: &str = "payload-client-upload-receipt-v1";
pub const LIFETIME: u64 = 6 * 60 * 60 * 1000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Receipt {
    #[serde(rename = "_objectKey", skip_serializing_if = "Option::is_none")]
    pub object_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub adapter_data: Option<Document>,
    pub allow_overwrite: bool,
    pub collection_slug: String,
    pub expires_at: u64,
    pub filename: String,
    pub file_prefix: String,
    pub storage_file_path: String,
    #[serde(rename = "uploadSessionID", skip_serializing_if = "Option::is_none")]
    pub upload_session_id: Option<Value>,
    pub user_collection: Option<String>,
    #[serde(rename = "userID")]
    pub user_id: Value,
}

pub fn invalid_reference() -> Error {
    Error::api("Invalid upload reference.", StatusCode::BAD_REQUEST)
}

fn user(req: &Req) -> (Option<String>, Value) {
    let user = req.user.as_ref();
    let id = user.and_then(|user| user.get("id")).cloned();
    let collection = user.map(|user| user.collection().to_owned());
    (collection, id.unwrap_or_default())
}

impl Receipt {
    pub fn sign(mut self, req: &Req) -> Result<String> {
        self.expires_at = now() + LIFETIME;
        (self.user_collection, self.user_id) = user(req);
        sign(req, DOMAIN, &self)
    }

    pub fn read(
        req: &Req,
        signed: Option<&Value>,
        collection: Option<&str>,
        filename: Option<&str>,
    ) -> Result<Self> {
        let signed = signed.and_then(Value::as_str);
        let receipt = signed.and_then(|signed| read_signed(req, DOMAIN, signed));
        let is_valid = |receipt: &Self| {
            receipt.expires_at > now()
                && user(req) == (receipt.user_collection.clone(), receipt.user_id.clone())
                && collection.is_none_or(|collection| receipt.collection_slug == collection)
                && filename.is_none_or(|filename| receipt.filename == filename)
        };
        receipt.filter(is_valid).ok_or_else(invalid_reference)
    }

    pub fn with_adapter_data(
        req: &Req,
        signed: Option<&Value>,
        collection: Option<&str>,
        data: Document,
    ) -> Result<String> {
        let mut receipt = Self::read(req, signed, collection, None)?;
        receipt.adapter_data.get_or_insert_default().extend(data);
        sign(req, DOMAIN, &receipt)
    }
}
