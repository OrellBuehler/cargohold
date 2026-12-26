use base64::{Engine, engine::general_purpose::STANDARD_NO_PAD};
use bytes::Bytes;
use cargohold_contracts::{Error, File, Result, Value};
use cargohold_files::{base_name, file_from_url};
use http::StatusCode;

use super::{Call, ToolResponse};

fn refused(message: impl Into<String>) -> Error {
    Error::api(message, StatusCode::BAD_REQUEST)
}

pub(super) fn instructions(call: &Call) -> ToolResponse {
    ToolResponse::error(format!(
        "Error getting upload instructions for collection \"{}\": Direct uploads are not implemented yet. Use externalURL or base64.",
        call.data.slug
    ))
}

pub(super) async fn read_file(call: &Call, file: &Value) -> Result<Option<File>> {
    let text = |name: &str| file[name].as_str();
    let slug = &call.data.slug;
    let req = &call.data.req;
    let source = match text("source") {
        None => return Ok(None),
        Some(source) => source,
    };
    if source == "externalURL" {
        let url = text("url").unwrap_or_default();
        let file = file_from_url(req, slug, url, text("name"), true).await?;
        return Ok(Some(file));
    }
    if source != "base64" {
        return Err(refused(
            "Direct uploads are not implemented yet. Use externalURL or base64.",
        ));
    }
    let collection = req.cms.config.collection(slug);
    if collection.is_none_or(|collection| collection.upload.get().is_none()) {
        return Err(refused(format!(
            "Collection \"{slug}\" does not support file uploads."
        )));
    }
    let data = decoded(text("data").unwrap_or_default())?;
    let limit = req.cms.config.upload.limits.get("fileSize");
    match limit.and_then(Value::as_f64) {
        Some(limit) if data.len() as f64 > limit => {
            return Err(refused(format!(
                "File exceeds the {limit} byte upload limit."
            )));
        }
        _ => {}
    }
    Ok(Some(File {
        mimetype: text("mimeType").unwrap_or_default().into(),
        name: base_name(text("name").unwrap_or_default())?,
        size: data.len() as u64,
        data,
        temp_file_path: None,
        upload_reference: None,
    }))
}

fn decoded(text: &str) -> Result<Bytes> {
    let text: String = text.split_whitespace().collect();
    let trimmed = text.trim_end_matches('=');
    let decoded = STANDARD_NO_PAD.decode(trimmed);
    match decoded {
        Ok(data) if text.len() - trimmed.len() <= 2 => Ok(data.into()),
        _ => Err(refused("File data must be valid base64.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_valid_base64_is_read() {
        let read = |text: &str| decoded(text).ok();
        assert_eq!(read("aGVs\n bG8="), Some(Bytes::from("hello")));
        assert_eq!(read("aGVsbG8"), Some(Bytes::from("hello")));
        for text in ["aGVsbG9=", "aGVs*", "aGVsb", "aGVsbG8==="] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
