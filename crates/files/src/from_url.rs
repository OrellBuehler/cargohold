use cargohold_contracts::{Error, File, Req, Result};
use http::StatusCode;
use percent_encoding::percent_decode_str;

use crate::{address::check_policy, data::ExternalFile, fetch::download, names::base_name};

pub async fn file_from_url(
    req: &Req,
    collection: &str,
    url: &str,
    name: Option<&str>,
    requires_list: bool,
) -> Result<File> {
    let bad_request = |message: &str| Error::api(message, StatusCode::BAD_REQUEST);
    let config = &req.cms.config;
    let collection = config.collection(collection);
    let upload = collection
        .and_then(|collection| collection.upload.get())
        .ok_or_else(|| bad_request("This collection does not support file uploads."))?;
    let url = check_policy(upload, url, requires_list)?;
    let last = url.path().rsplit('/').next().unwrap_or_default();
    let last = percent_decode_str(last)
        .decode_utf8()
        .unwrap_or(last.into());
    let last = if last.is_empty() { "upload" } else { &last };
    let external = ExternalFile {
        filename: base_name(name.unwrap_or(last))?,
        url: url.into(),
    };
    let mut file = download(req, upload, &external).await?;
    let mime_type = file.mimetype.split(';').next().unwrap_or_default();
    file.mimetype = match mime_type {
        "" => "application/octet-stream".into(),
        mime_type => mime_type.into(),
    };
    let limit = config.upload.limits.get("fileSize");
    match limit.and_then(|limit| limit.as_f64()) {
        Some(limit) if file.size as f64 > limit => Err(bad_request(&format!(
            "File exceeds the {limit} byte upload limit."
        ))),
        _ => Ok(file),
    }
}
