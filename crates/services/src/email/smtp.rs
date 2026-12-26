use std::{
    net::IpAddr,
    sync::{Arc, OnceLock},
};

use async_trait::async_trait;
use cargohold_contracts::{
    EmailAdapter, EmailAttachment, EmailMessage, Error, Result, Value, json,
};
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{
        Attachment, Mailbox, Mailboxes, MultiPart, MultiPartBuilder, SinglePart,
        header::{ContentType, HeaderName, HeaderValue},
    },
    transport::smtp::{
        authentication::Credentials,
        client::{Tls, TlsParameters},
    },
};

use percent_encoding::percent_decode_str;
use url::Url;

use super::redirect;

type Transport = AsyncSmtpTransport<Tokio1Executor>;

#[derive(Clone)]
pub struct SmtpEmail {
    credentials: Option<Credentials>,
    default_from_address: String,
    default_from_name: String,
    host: String,
    ignore_tls: bool,
    override_recipient: Option<String>,
    port: Option<u16>,
    secure: Option<bool>,
    skip_verify: bool,
    transport: Arc<OnceLock<Transport>>,
}

pub fn smtp_email(
    default_from_address: impl Into<String>,
    default_from_name: impl Into<String>,
) -> SmtpEmail {
    SmtpEmail {
        credentials: None,
        default_from_address: default_from_address.into(),
        default_from_name: default_from_name.into(),
        host: "localhost".into(),
        ignore_tls: false,
        override_recipient: None,
        port: None,
        secure: None,
        skip_verify: false,
        transport: Arc::default(),
    }
}

impl SmtpEmail {
    pub fn credentials(mut self, user: impl Into<String>, password: impl Into<String>) -> Self {
        let (user, password) = (user.into(), password.into());
        let is_empty = user.is_empty() && password.is_empty();
        self.credentials = (!is_empty).then(|| Credentials::new(user, password));
        self
    }

    pub fn host(mut self, host: impl Into<String>) -> Self {
        self.host = host.into();
        self
    }

    pub fn ignore_tls(mut self, ignore_tls: bool) -> Self {
        self.ignore_tls = ignore_tls;
        self
    }

    pub fn override_recipient(mut self, address: impl Into<String>) -> Self {
        self.override_recipient = Some(address.into());
        self
    }

    pub fn port(mut self, port: u16) -> Self {
        self.port = Some(port).filter(|port| *port > 0);
        self
    }

    pub fn secure(mut self, secure: bool) -> Self {
        self.secure = Some(secure);
        self
    }

    pub fn skip_verify(mut self, skip_verify: bool) -> Self {
        self.skip_verify = skip_verify;
        self
    }

    pub fn url(self, url: impl Into<String>) -> Self {
        let url = url.into();
        let Ok(address) = Url::parse(&url) else {
            return if url.is_empty() { self } else { self.host(url) };
        };
        let text = |text: &str| percent_decode_str(text).decode_utf8_lossy().into_owned();
        let user = text(address.username());
        let password = text(address.password().unwrap_or_default());
        self.host(address.host_str().unwrap_or("localhost"))
            .port(address.port().unwrap_or_default())
            .secure(address.scheme() == "smtps")
            .credentials(user, password)
    }

    fn is_local(&self) -> bool {
        let address = self.host.parse::<IpAddr>();
        self.host == "localhost" || address.is_ok_and(|address| address.is_loopback())
    }

    fn tls(&self, is_secure: bool) -> Result<Tls> {
        if self.ignore_tls {
            return Ok(Tls::None);
        }
        let _ = rustls_graviola::default_provider().install_default();
        let parameters = TlsParameters::new(self.host.clone())?;
        Ok(if is_secure {
            Tls::Wrapper(parameters)
        } else if self.credentials.is_some() && !self.is_local() {
            Tls::Required(parameters)
        } else {
            Tls::Opportunistic(parameters)
        })
    }

    fn transport(&self) -> Result<&Transport> {
        if let Some(transport) = self.transport.get() {
            return Ok(transport);
        }
        let is_secure = self.secure.unwrap_or(self.port == Some(465));
        let port = self.port.unwrap_or(if is_secure { 465 } else { 587 });
        let mut builder = Transport::builder_dangerous(&self.host)
            .port(port)
            .tls(self.tls(is_secure)?);
        if let Some(credentials) = &self.credentials {
            builder = builder.credentials(credentials.clone());
        }
        Ok(self.transport.get_or_init(|| builder.build()))
    }

    fn message(&self, mut message: EmailMessage) -> Result<Message> {
        let body = body(&mut message)?;
        let from = match &message.from {
            Some(from) => mailbox(from)?,
            None => Mailbox::new(
                Some(self.default_from_name.clone()),
                self.default_from_address.parse()?,
            ),
        };
        let mut id = [0; 16];
        getrandom::fill(&mut id).map_err(|error| Error::internal(error.to_string()))?;
        let id = u128::from_ne_bytes(id);
        let mut builder = Message::builder()
            .message_id(Some(format!("<{id:032x}@{}>", from.email.domain())))
            .date_now()
            .subject(message.subject.unwrap_or_default())
            .from(from);
        for to in mailboxes(&message.to)? {
            builder = builder.to(to);
        }
        for cc in mailboxes(&message.cc)? {
            builder = builder.cc(cc);
        }
        for bcc in mailboxes(&message.bcc)? {
            builder = builder.bcc(bcc);
        }
        for reply_to in mailboxes(message.reply_to.as_slice())? {
            builder = builder.reply_to(reply_to);
        }
        for (name, value) in message.headers {
            let name = HeaderName::new_from_ascii(name)?;
            builder = builder.raw_header(HeaderValue::new(name, value));
        }
        Ok(match body {
            Body::Single(part) => builder.singlepart(part)?,
            Body::Multiple(parts) => builder.multipart(parts)?,
        })
    }
}

fn mailbox(address: &str) -> Result<Mailbox> {
    let error = |_| Error::internal(format!("{address:?} is not an email address"));
    address.parse().map_err(error)
}

fn mailboxes(addresses: &[String]) -> Result<Vec<Mailbox>> {
    let mut found = Vec::new();
    for address in addresses {
        let error = |_| Error::internal(format!("{address:?} is not an email address"));
        found.extend(address.parse::<Mailboxes>().map_err(error)?);
    }
    Ok(found)
}

fn attached(attachment: EmailAttachment) -> Result<SinglePart> {
    let kind = attachment.content_type.as_deref();
    let kind = ContentType::parse(kind.unwrap_or("application/octet-stream"))?;
    let part = match (attachment.cid, attachment.filename) {
        (Some(cid), name) if name.is_empty() => Attachment::new_inline(cid),
        (Some(cid), name) => Attachment::new_inline_with_name(cid, name),
        (None, name) => Attachment::new(name),
    };
    Ok(part.body(attachment.content.to_vec(), kind))
}

enum Body {
    Single(SinglePart),
    Multiple(MultiPart),
}

impl Body {
    fn first_of(self, parts: MultiPartBuilder) -> MultiPart {
        match self {
            Self::Single(part) => parts.singlepart(part),
            Self::Multiple(part) => parts.multipart(part),
        }
    }

    fn with(self, attachments: Vec<EmailAttachment>, parts: MultiPartBuilder) -> Result<Self> {
        if attachments.is_empty() {
            return Ok(self);
        }
        let mut parts = self.first_of(parts);
        for attachment in attachments {
            parts = parts.singlepart(attached(attachment)?);
        }
        Ok(Self::Multiple(parts))
    }
}

fn body(message: &mut EmailMessage) -> Result<Body> {
    let html = message.html.take();
    let (inline, attachments): (Vec<_>, Vec<_>) = std::mem::take(&mut message.attachments)
        .into_iter()
        .partition(|attachment| html.is_some() && attachment.cid.is_some());
    let text = message.text.take();
    let texts = match (text, html) {
        (text, None) => Body::Single(SinglePart::plain(text.unwrap_or_default())),
        (text, Some(html)) => {
            let html = Body::Single(SinglePart::html(html)).with(inline, MultiPart::related())?;
            match text {
                None => html,
                Some(text) => {
                    let text = MultiPart::alternative().singlepart(SinglePart::plain(text));
                    Body::Multiple(match html {
                        Body::Single(html) => text.singlepart(html),
                        Body::Multiple(html) => text.multipart(html),
                    })
                }
            }
        }
    };
    texts.with(attachments, MultiPart::mixed())
}

#[async_trait]
impl EmailAdapter for SmtpEmail {
    fn name(&self) -> &str {
        "nodemailer"
    }

    fn default_from_address(&self) -> &str {
        &self.default_from_address
    }

    fn default_from_name(&self) -> &str {
        &self.default_from_name
    }

    async fn send(&self, mut message: EmailMessage) -> Result<Value> {
        redirect(&mut message, self.override_recipient.as_ref());
        let message = self.message(message)?;
        let envelope = message.envelope().clone();
        let to: Vec<_> = envelope.to().iter().map(ToString::to_string).collect();
        let id = message.headers().get_raw("Message-ID").map(String::from);
        let response = self.transport()?.send(message).await?;
        let text: Vec<_> = response.message().collect();
        Ok(json!({
            "accepted": to,
            "envelope": { "from": envelope.from().map(ToString::to_string), "to": to },
            "messageId": id,
            "response": format!("{} {}", response.code(), text.join(" ")),
        }))
    }

    async fn verify(&self) -> Result<()> {
        if self.skip_verify || self.transport()?.test_connection().await? {
            return Ok(());
        }
        Err(Error::internal("The mail server does not answer"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_holds_the_server_and_the_login() {
        let email = || smtp_email("test@example.com", "Test");
        let own = email().url("smtps://shop%40example.com:a%2Fb@mail.example.com");
        assert_eq!((own.host.as_str(), own.port), ("mail.example.com", None));
        let login = Credentials::new("shop@example.com".into(), "a/b".into());
        assert_eq!((own.credentials, own.secure), (Some(login), Some(true)));
        let own = email().url("smtp://localhost:1025");
        assert_eq!((own.port, own.secure), (Some(1025), Some(false)));
        assert_eq!(own.credentials, None);
        let own = email().url("").port(0).credentials("", "");
        assert_eq!((own.host.as_str(), own.port), ("localhost", None));
        assert_eq!(own.credentials, None);
    }

    #[test]
    fn passwords_are_only_sent_encrypted_to_other_machines() {
        let email = smtp_email("test@example.com", "Test").credentials("user", "password");
        assert!(matches!(email.tls(false).unwrap(), Tls::Opportunistic(_)));
        let email = email.host("smtp.example.com");
        assert!(matches!(email.tls(false).unwrap(), Tls::Required(_)));
        assert!(matches!(email.tls(true).unwrap(), Tls::Wrapper(_)));
        assert!(matches!(email.ignore_tls(true).tls(true), Ok(Tls::None)));
    }
}
