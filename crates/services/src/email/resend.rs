use async_trait::async_trait;
use base64::{Engine, prelude::BASE64_STANDARD};
use cargohold_contracts::{EmailAdapter, EmailMessage, Error, Result, Value, json};
use http::StatusCode;
use url::Url;

use super::redirect;
use crate::net::post_json;

#[derive(Clone)]
pub struct ResendEmail {
    api_key: String,
    default_from_address: String,
    default_from_name: String,
    endpoint: String,
    override_recipient: Option<String>,
}

pub fn resend_email(
    api_key: impl Into<String>,
    default_from_address: impl Into<String>,
    default_from_name: impl Into<String>,
) -> ResendEmail {
    ResendEmail {
        api_key: api_key.into(),
        default_from_address: default_from_address.into(),
        default_from_name: default_from_name.into(),
        endpoint: "https://api.resend.com/emails".into(),
        override_recipient: None,
    }
}

impl ResendEmail {
    pub fn endpoint(mut self, url: impl Into<String>) -> Self {
        self.endpoint = url.into();
        self
    }

    pub fn override_recipient(mut self, address: impl Into<String>) -> Self {
        self.override_recipient = Some(address.into());
        self
    }

    fn body(&self, message: EmailMessage) -> Result<Value> {
        let default_from = || format!("{} <{}>", self.default_from_name, self.default_from_address);
        let mut attachments = Vec::new();
        for attachment in &message.attachments {
            let error = |message| Err(Error::api(message, StatusCode::BAD_REQUEST));
            if attachment.filename.is_empty() {
                return error("Attachment is missing filename");
            }
            let mut value = json!({
                "content": BASE64_STANDARD.encode(&attachment.content),
                "filename": attachment.filename,
            });
            if let Some(kind) = &attachment.content_type {
                value["content_type"] = kind.as_str().into();
            }
            if let Some(cid) = &attachment.cid {
                value["content_id"] = cid.as_str().into();
            }
            attachments.push(value);
        }
        let mut body = json!({
            "from": message.from.unwrap_or_else(default_from),
            "subject": message.subject.unwrap_or_default(),
            "to": message.to,
            "attachments": attachments,
            "headers": message.headers,
            "html": message.html.unwrap_or_default(),
            "text": message.text.unwrap_or_default(),
        });
        for (name, addresses) in [("bcc", message.bcc), ("cc", message.cc)] {
            if !addresses.is_empty() {
                body[name] = json!(addresses);
            }
        }
        if let Some(address) = message.reply_to {
            body["reply_to"] = address.into();
        }
        Ok(body)
    }
}

#[async_trait]
impl EmailAdapter for ResendEmail {
    fn name(&self) -> &str {
        "resend-rest"
    }

    fn default_from_address(&self) -> &str {
        &self.default_from_address
    }

    fn default_from_name(&self) -> &str {
        &self.default_from_name
    }

    async fn send(&self, mut message: EmailMessage) -> Result<Value> {
        redirect(&mut message, self.override_recipient.as_ref());
        let url = Url::parse(&self.endpoint)?;
        let body = self.body(message)?;
        let (status, answer) = post_json(&url, &self.api_key, &body).await?;
        let data = serde_json::from_slice::<Value>(&answer).unwrap_or_default();
        if status.is_success() && data.get("id").is_some() {
            return Ok(data);
        }
        let text = |key: &str| data[key].as_str().filter(|text| !text.is_empty());
        let has_error = data.get("statusCode").is_some();
        let reason = match (text("name"), text("message")) {
            (Some(name), Some(message)) if has_error => format!(": {name} - {message}"),
            _ if answer.is_empty() => String::new(),
            _ => format!(" - {}", String::from_utf8_lossy(&answer)),
        };
        let status = data["statusCode"]
            .as_u64()
            .and_then(|status| StatusCode::from_u16(u16::try_from(status).ok()?).ok())
            .unwrap_or(status);
        Err(Error::api(format!("Error sending email{reason}"), status))
    }
}
