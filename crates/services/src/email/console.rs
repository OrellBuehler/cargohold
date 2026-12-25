use async_trait::async_trait;
use cargohold_contracts::{EmailAdapter, EmailMessage, Result, Value};

#[derive(Clone, Debug)]
pub struct ConsoleEmail;

pub fn console_email() -> ConsoleEmail {
    ConsoleEmail
}

#[async_trait]
impl EmailAdapter for ConsoleEmail {
    fn name(&self) -> &str {
        "console"
    }

    fn default_from_address(&self) -> &str {
        "info@payloadcms.com"
    }

    fn default_from_name(&self) -> &str {
        "Payload"
    }

    async fn send(&self, message: EmailMessage) -> Result<Value> {
        tracing::info!(
            "Email attempted without being configured. To: '{}', Subject: '{}'",
            message.to.join(", "),
            message.subject.unwrap_or_default()
        );
        Ok(Value::Null)
    }
}
