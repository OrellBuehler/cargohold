use std::{env, path::PathBuf};

use base64::{
    Engine,
    prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD},
};
use bytes::Bytes;
use cargohold_contracts::{Error, Result, Secret, Value, json};
use cargohold_files::{Client, Outbound};
use graviola::signing::rsa::SigningKey;
use http::{
    HeaderValue, Method, StatusCode,
    header::{AUTHORIZATION, CONTENT_TYPE},
};
use jiff::{SignedDuration, Timestamp};
use serde::Deserialize;
use tokio::sync::Mutex;
use url::Url;

use crate::{answer::Answer, canonical::encode_query};

const MARGIN: SignedDuration = SignedDuration::from_mins(5);
const METADATA: &str = "http://metadata.google.internal/computeMetadata/v1/instance";
const SCOPE: &str = "https://www.googleapis.com/auth/devstorage.full_control";
const SIGNING: &str = "https://iamcredentials.googleapis.com/v1/projects/-/serviceAccounts";
const TOKENS: &str = "https://oauth2.googleapis.com/token";

#[derive(Clone, Debug, Deserialize)]
pub struct ServiceAccount {
    pub client_email: String,
    #[serde(deserialize_with = "secret")]
    pub private_key: Secret,
}

impl ServiceAccount {
    pub fn new(client_email: impl Into<String>, private_key: impl Into<Secret>) -> Self {
        Self {
            client_email: client_email.into(),
            private_key: private_key.into(),
        }
    }
}

fn secret<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Secret, D::Error> {
    String::deserialize(deserializer).map(Secret)
}

#[derive(Clone, Default)]
pub enum CredentialSource {
    #[default]
    Environment,
    File(PathBuf),
    Fixed(ServiceAccount),
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum KeyFile {
    AuthorizedUser {
        client_id: String,
        client_secret: String,
        refresh_token: String,
    },
    ServiceAccount(ServiceAccount),
}

enum Account {
    File(KeyFile),
    Instance,
}

#[derive(Deserialize)]
struct Issued {
    access_token: String,
    expires_in: i64,
}

struct Token {
    expires: Timestamp,
    token: String,
}

pub enum Signer {
    Key { email: String, key: Box<SigningKey> },
    Service { email: String, token: String },
}

impl Signer {
    pub fn email(&self) -> &str {
        match self {
            Self::Key { email, .. } | Self::Service { email, .. } => email,
        }
    }

    pub async fn sign(&self, client: &Client, text: &[u8]) -> Result<Vec<u8>> {
        let (email, token) = match self {
            Self::Key { key, .. } => return sign(key, text),
            Self::Service { email, token } => (email, token),
        };
        let url = Url::parse(&format!("{SIGNING}/{email}:signBlob"))?;
        let mut outbound = Outbound::new(Method::POST, url);
        let body = json!({ "payload": BASE64_STANDARD.encode(text) });
        outbound.payload = body.to_string().into();
        let headers = &mut outbound.headers;
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
        headers.insert(AUTHORIZATION, format!("Bearer {token}").try_into()?);
        let answer: Value = serde_json::from_slice(&send(client, &outbound).await?)?;
        let signature = answer["signedBlob"].as_str();
        let signature = signature.ok_or_else(|| Error::internal("Google signed nothing"))?;
        Ok(BASE64_STANDARD.decode(signature)?)
    }
}

pub fn read_key(pem: &str) -> Result<SigningKey> {
    let invalid = || Error::internal("The private key of the Google service account is not valid.");
    let lines = pem.lines().map(str::trim);
    let data: String = lines.filter(|line| !line.starts_with("-----")).collect();
    let data = BASE64_STANDARD.decode(data).map_err(|_| invalid())?;
    let key = SigningKey::from_pkcs8_der(&data).or_else(|_| SigningKey::from_pkcs1_der(&data));
    key.map_err(|_| invalid())
}

fn sign(key: &SigningKey, text: &[u8]) -> Result<Vec<u8>> {
    let mut signature = vec![0; key.modulus_len_bytes()];
    match key.sign_pkcs1_sha256(&mut signature, text) {
        Ok(_) => Ok(signature),
        Err(error) => Err(Error::internal(format!(
            "Signing for GCS failed: {error:?}"
        ))),
    }
}

pub fn assertion(account: &ServiceAccount, now: Timestamp) -> Result<String> {
    let now = now.as_second();
    let claims = json!({
        "iss": account.client_email.as_str(),
        "scope": SCOPE,
        "aud": TOKENS,
        "iat": now,
        "exp": now + 3600,
    });
    let encode = |value: Value| BASE64_URL_SAFE_NO_PAD.encode(value.to_string());
    let header = encode(json!({ "alg": "RS256", "typ": "JWT" }));
    let text = format!("{header}.{}", encode(claims));
    let signature = sign(&read_key(&account.private_key)?, text.as_bytes())?;
    Ok(format!(
        "{text}.{}",
        BASE64_URL_SAFE_NO_PAD.encode(signature)
    ))
}

async fn send(client: &Client, outbound: &Outbound) -> Result<Bytes> {
    let answer = Answer::read(client.send(outbound).await?).await?;
    match answer.status {
        StatusCode::OK => Ok(answer.body),
        status => Err(Error::internal(format!(
            "{} answered {status} when asked for credentials for GCS: {}",
            outbound.url.host_str().unwrap_or_default(),
            answer.text()
        ))),
    }
}

async fn ask_instance(client: &Client, path: &str) -> Result<Bytes> {
    let mut outbound = Outbound::new(Method::GET, Url::parse(&format!("{METADATA}/{path}"))?);
    let flavor = HeaderValue::from_static("Google");
    outbound.headers.insert("metadata-flavor", flavor);
    send(client, &outbound).await
}

async fn exchange(client: &Client, fields: &[(&str, &str)]) -> Result<Issued> {
    let mut outbound = Outbound::new(Method::POST, Url::parse(TOKENS)?);
    let fields = fields.iter();
    let form = encode_query(fields.map(|(name, value)| ((*name).into(), (*value).into())));
    outbound.payload = form.into();
    let form = HeaderValue::from_static("application/x-www-form-urlencoded");
    outbound.headers.insert(CONTENT_TYPE, form);
    Ok(serde_json::from_slice(&send(client, &outbound).await?)?)
}

fn default_file() -> Option<PathBuf> {
    let variable = |name: &str| env::var_os(name).filter(|value| !value.is_empty());
    if let Some(path) = variable("GOOGLE_APPLICATION_CREDENTIALS") {
        return Some(path.into());
    }
    let folder = match variable("APPDATA") {
        Some(folder) if cfg!(windows) => PathBuf::from(folder),
        _ => PathBuf::from(variable("HOME")?).join(".config"),
    };
    let path = folder.join("gcloud/application_default_credentials.json");
    path.exists().then_some(path)
}

pub struct Loader {
    source: CredentialSource,
    token: Mutex<Option<Token>>,
}

impl Loader {
    pub fn new(source: CredentialSource) -> Self {
        Self {
            source,
            token: Mutex::new(None),
        }
    }

    async fn account(&self) -> Result<Account> {
        let path = match &self.source {
            CredentialSource::Fixed(account) => {
                return Ok(Account::File(KeyFile::ServiceAccount(account.clone())));
            }
            CredentialSource::File(path) => Some(path.clone()),
            CredentialSource::Environment => default_file(),
        };
        let Some(path) = path else {
            return Ok(Account::Instance);
        };
        let data = tokio::fs::read(&path).await?;
        let file = serde_json::from_slice(&data).map_err(|error| {
            let path = path.display();
            Error::internal(format!(
                "The Google credentials in {path} are not usable: {error}"
            ))
        })?;
        Ok(Account::File(file))
    }

    async fn issue(&self, client: &Client) -> Result<Issued> {
        match self.account().await? {
            Account::File(KeyFile::ServiceAccount(account)) => {
                let assertion = assertion(&account, Timestamp::now())?;
                let kind = "urn:ietf:params:oauth:grant-type:jwt-bearer";
                exchange(client, &[("assertion", &assertion), ("grant_type", kind)]).await
            }
            Account::File(KeyFile::AuthorizedUser {
                client_id,
                client_secret,
                refresh_token,
            }) => {
                let fields = [
                    ("client_id", &*client_id),
                    ("client_secret", &client_secret),
                    ("grant_type", "refresh_token"),
                    ("refresh_token", &refresh_token),
                ];
                exchange(client, &fields).await
            }
            Account::Instance => {
                let answer = ask_instance(client, "service-accounts/default/token").await;
                let answer = answer.map_err(|_| {
                    Error::internal(
                        "There are no credentials for GCS. Set them in the config, or set \
                         GOOGLE_APPLICATION_CREDENTIALS.",
                    )
                })?;
                Ok(serde_json::from_slice(&answer)?)
            }
        }
    }

    pub async fn token(&self, client: &Client) -> Result<String> {
        let mut token = self.token.lock().await;
        let deadline = Timestamp::now() + MARGIN;
        if let Some(known) = token.as_ref().filter(|token| token.expires > deadline) {
            return Ok(known.token.clone());
        }
        let issued = self.issue(client).await?;
        let expires = Timestamp::now() + SignedDuration::from_secs(issued.expires_in);
        let issued = token.insert(Token {
            expires,
            token: issued.access_token,
        });
        Ok(issued.token.clone())
    }

    pub async fn signer(&self, client: &Client) -> Result<Signer> {
        match self.account().await? {
            Account::File(KeyFile::ServiceAccount(account)) => Ok(Signer::Key {
                key: Box::new(read_key(&account.private_key)?),
                email: account.client_email,
            }),
            Account::File(KeyFile::AuthorizedUser { .. }) => Err(Error::internal(
                "Uploads from the browser to GCS need the credentials of a service account.",
            )),
            Account::Instance => {
                let email = ask_instance(client, "service-accounts/default/email").await?;
                Ok(Signer::Service {
                    email: String::from_utf8(email.to_vec())?.trim().into(),
                    token: self.token(client).await?,
                })
            }
        }
    }
}
