use std::env;

use bytes::Bytes;
use cargohold_contracts::{Error, Function, Result, Secret};
use cargohold_files::{Client, Outbound};
use http::{HeaderName, Method, StatusCode, header::AUTHORIZATION};
use jiff::{SignedDuration, Timestamp};
use serde::Deserialize;
use tokio::sync::Mutex;
use url::Url;

use super::sign::Credentials;
use crate::{answer::Answer, canonical::encode_query, xml};

const CONTAINER: &str = "http://169.254.170.2";
const INSTANCE: &str = "http://169.254.169.254/latest";
const MARGIN: SignedDuration = SignedDuration::from_mins(5);

#[derive(Clone)]
pub enum CredentialSource {
    Environment,
    Fixed(Credentials),
    Function(Function<(), Credentials>),
}

struct Loaded {
    credentials: Credentials,
    expires: Option<Timestamp>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Issued {
    access_key_id: String,
    expiration: Option<String>,
    secret_access_key: String,
    token: Option<String>,
}

impl From<Issued> for Loaded {
    fn from(issued: Issued) -> Self {
        Self {
            credentials: Credentials {
                access_key_id: issued.access_key_id,
                secret_access_key: issued.secret_access_key.into(),
                session_token: issued.token.map(Secret),
            },
            expires: issued.expiration.and_then(|time| time.parse().ok()),
        }
    }
}

fn variable(name: &str) -> Option<String> {
    env::var(name).ok().filter(|value| !value.is_empty())
}

#[derive(Default)]
pub struct Loader {
    loaded: Mutex<Option<Loaded>>,
}

impl Loader {
    pub async fn load(
        &self,
        source: &CredentialSource,
        client: &Client,
        region: &str,
    ) -> Result<Credentials> {
        match source {
            CredentialSource::Fixed(credentials) => return Ok(credentials.clone()),
            CredentialSource::Function(function) => return function.call(()).await,
            CredentialSource::Environment => {}
        }
        let mut loaded = self.loaded.lock().await;
        let deadline = Timestamp::now() + MARGIN;
        let is_fresh = |loaded: &&Loaded| loaded.expires.is_none_or(|expires| expires > deadline);
        if let Some(loaded) = loaded.as_ref().filter(is_fresh) {
            return Ok(loaded.credentials.clone());
        }
        let found = find(client, region).await?;
        Ok(loaded.insert(found).credentials.clone())
    }
}

async fn find(client: &Client, region: &str) -> Result<Loaded> {
    if let (Some(id), Some(secret)) = (
        variable("AWS_ACCESS_KEY_ID"),
        variable("AWS_SECRET_ACCESS_KEY"),
    ) {
        let mut credentials = Credentials::new(id, secret);
        credentials.session_token = variable("AWS_SESSION_TOKEN").map(Secret);
        return Ok(Loaded {
            credentials,
            expires: None,
        });
    }
    if let (Some(role), Some(path)) = (
        variable("AWS_ROLE_ARN"),
        variable("AWS_WEB_IDENTITY_TOKEN_FILE"),
    ) {
        return of_web_identity(client, region, &role, &path).await;
    }
    let full = variable("AWS_CONTAINER_CREDENTIALS_FULL_URI");
    let relative = variable("AWS_CONTAINER_CREDENTIALS_RELATIVE_URI");
    if let Some(url) = relative.map(|path| format!("{CONTAINER}{path}")).or(full) {
        let token = match variable("AWS_CONTAINER_AUTHORIZATION_TOKEN_FILE") {
            Some(path) => Some(tokio::fs::read_to_string(path).await?.trim().to_owned()),
            None => variable("AWS_CONTAINER_AUTHORIZATION_TOKEN"),
        };
        let header = token.map(|token| (AUTHORIZATION, token));
        return read(&get(client, &url, header).await?);
    }
    if variable("AWS_EC2_METADATA_DISABLED").is_none_or(|value| value != "true") {
        return of_instance(client).await;
    }
    Err(missing())
}

fn missing() -> Error {
    Error::internal(
        "There are no credentials for S3. Set them in the config, or set AWS_ACCESS_KEY_ID and \
         AWS_SECRET_ACCESS_KEY.",
    )
}

fn read(body: &Bytes) -> Result<Loaded> {
    Ok(serde_json::from_slice::<Issued>(body)?.into())
}

async fn send(client: &Client, outbound: &Outbound) -> Result<Bytes> {
    let answer = Answer::read(client.send(outbound).await?).await?;
    match answer.status {
        StatusCode::OK => Ok(answer.body),
        status => Err(Error::internal(format!(
            "{} answered {status} when asked for credentials for S3",
            outbound.url.host_str().unwrap_or_default()
        ))),
    }
}

async fn get(client: &Client, url: &str, header: Option<(HeaderName, String)>) -> Result<Bytes> {
    let mut outbound = Outbound::new(Method::GET, Url::parse(url)?);
    if let Some((name, value)) = header {
        outbound.headers.insert(name, value.try_into()?);
    }
    send(client, &outbound).await
}

async fn of_instance(client: &Client) -> Result<Loaded> {
    let mut outbound = Outbound::new(Method::PUT, Url::parse(&format!("{INSTANCE}/api/token"))?);
    let lifetime = HeaderName::from_static("x-aws-ec2-metadata-token-ttl-seconds");
    outbound.headers.insert(lifetime, 21600.into());
    let token = send(client, &outbound).await.map_err(|_| missing())?;
    let token = String::from_utf8(token.to_vec())?;
    let header = || {
        let name = HeaderName::from_static("x-aws-ec2-metadata-token");
        Some((name, token.clone()))
    };
    let roles = format!("{INSTANCE}/meta-data/iam/security-credentials/");
    let role = get(client, &roles, header()).await?;
    let role = String::from_utf8(role.to_vec())?;
    let role = role.lines().next().unwrap_or_default();
    read(&get(client, &format!("{roles}{role}"), header()).await?)
}

async fn of_web_identity(client: &Client, region: &str, role: &str, path: &str) -> Result<Loaded> {
    let token = tokio::fs::read_to_string(path).await?;
    let session = variable("AWS_ROLE_SESSION_NAME").unwrap_or_else(|| "cargohold".into());
    let query = encode_query([
        ("Action".into(), "AssumeRoleWithWebIdentity".into()),
        ("RoleArn".into(), role.into()),
        ("RoleSessionName".into(), session.into()),
        ("Version".into(), "2011-06-15".into()),
        ("WebIdentityToken".into(), token.trim().into()),
    ]);
    let url = format!("https://sts.{region}.amazonaws.com/?{query}");
    let answer = get(client, &url, None).await?;
    let answer = std::str::from_utf8(&answer)?;
    let text = |name: &str| {
        let text = xml::text(answer, name);
        text.ok_or_else(|| Error::internal(format!("The answer for credentials has no {name}")))
    };
    let issued = Issued {
        access_key_id: text("AccessKeyId")?,
        expiration: text("Expiration").ok(),
        secret_access_key: text("SecretAccessKey")?,
        token: text("SessionToken").ok(),
    };
    Ok(issued.into())
}
