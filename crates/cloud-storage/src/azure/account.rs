use std::collections::{BTreeMap, HashMap};

use base64::{Engine, prelude::BASE64_STANDARD};
use cargohold_contracts::{Error, Result};
use hmac::{Hmac, KeyInit, Mac};
use http::{HeaderMap, Method, header::*};
use jiff::Timestamp;
use sha2::Sha256;
use url::Url;

use crate::canonical::encode_query;

const DEVELOPMENT: &str = "DefaultEndpointsProtocol=http;AccountName=devstoreaccount1;\
    AccountKey=Eby8vdM02xNOcqFlqUwJPLlmEtlCDXJ1OUzFT50uSRZ6IFsuFq2UVErCz4I6tq/\
    K1SZFPTOtr/KBHBeksoGMGw==;BlobEndpoint=http://127.0.0.1:10000/devstoreaccount1";
const VERSION: &str = "2026-04-06";

pub struct SharedKey {
    key: Vec<u8>,
    name: String,
}

pub enum Access {
    Key(SharedKey),
    Signature(String),
}

pub struct Account {
    pub access: Access,
    pub endpoint: String,
}

fn invalid() -> Error {
    Error::internal("The connection string of the Azure storage is not valid.")
}

impl Account {
    pub fn read(connection: &str) -> Result<Self> {
        let connection = match connection.trim_end_matches(';') {
            "UseDevelopmentStorage=true" => DEVELOPMENT,
            connection => connection,
        };
        let parts = connection.split(';').map(str::trim);
        let parts: HashMap<_, _> = parts.filter_map(|part| part.split_once('=')).collect();
        let part = |name: &str| parts.get(name).filter(|value| !value.is_empty()).copied();
        let name = part("AccountName");
        let endpoint = part("BlobEndpoint").map(str::to_owned).or_else(|| {
            let protocol = part("DefaultEndpointsProtocol").unwrap_or("https");
            let suffix = part("EndpointSuffix").unwrap_or("core.windows.net");
            Some(format!("{protocol}://{}.blob.{suffix}", name?))
        });
        let access = match part("AccountKey") {
            Some(key) => Access::Key(SharedKey {
                key: BASE64_STANDARD.decode(key).map_err(|_| invalid())?,
                name: name.ok_or_else(invalid)?.into(),
            }),
            None => {
                let signature = part("SharedAccessSignature").ok_or_else(invalid)?;
                Access::Signature(signature.trim_start_matches('?').into())
            }
        };
        let endpoint = endpoint.ok_or_else(invalid)?;
        Ok(Self {
            access,
            endpoint: endpoint.trim_end_matches('/').into(),
        })
    }
}

impl SharedKey {
    fn sign(&self, text: &str) -> Result<String> {
        let mut mac = Hmac::<Sha256>::new_from_slice(&self.key)?;
        mac.update(text.as_bytes());
        Ok(BASE64_STANDARD.encode(mac.finalize().into_bytes()))
    }

    fn resource(&self, url: &Url) -> String {
        let mut resource = format!("/{}{}", self.name, url.path());
        let mut query = BTreeMap::<String, Vec<String>>::new();
        for (name, value) in url.query_pairs() {
            let values = query.entry(name.to_lowercase()).or_default();
            values.push(value.into_owned());
        }
        for (name, mut values) in query {
            values.sort_unstable();
            resource.push_str(&format!("\n{name}:{}", values.join(",")));
        }
        resource
    }

    pub fn authorize(
        &self,
        method: &Method,
        url: &Url,
        headers: &mut HeaderMap,
        length: u64,
    ) -> Result<()> {
        let get = |name: HeaderName| -> Result<&str> {
            Ok(match headers.get(name) {
                Some(value) => value.to_str()?,
                None => "",
            })
        };
        let length = Some(length).filter(|length| *length > 0);
        let lines = [
            method.as_str(),
            get(CONTENT_ENCODING)?,
            get(CONTENT_LANGUAGE)?,
            &length.map(|length| length.to_string()).unwrap_or_default(),
            "",
            get(CONTENT_TYPE)?,
            "",
            get(IF_MODIFIED_SINCE)?,
            get(IF_MATCH)?,
            get(IF_NONE_MATCH)?,
            get(IF_UNMODIFIED_SINCE)?,
            get(RANGE)?,
        ];
        let own = headers.iter();
        let own = own.filter(|(name, _)| name.as_str().starts_with("x-ms-"));
        let mut sorted = BTreeMap::new();
        for (name, value) in own {
            sorted.insert(name.as_str(), value.to_str()?.trim());
        }
        let own: String = sorted
            .iter()
            .map(|(name, value)| format!("{name}:{value}\n"))
            .collect();
        let text = format!("{}\n{own}{}", lines.join("\n"), self.resource(url));
        let value = format!("SharedKey {}:{}", self.name, self.sign(&text)?);
        headers.insert(AUTHORIZATION, value.try_into()?);
        Ok(())
    }

    pub fn blob_signature(
        &self,
        place: &str,
        permission: &str,
        mime_type: &str,
        (from, until): (Timestamp, Timestamp),
    ) -> Result<String> {
        let time = |time: Timestamp| time.strftime("%Y-%m-%dT%H:%M:%SZ").to_string();
        let (from, until) = (time(from), time(until));
        let place = format!("/blob/{}/{place}", self.name);
        let text = [
            permission, &from, &until, &place, "", "", "", VERSION, "b", "", "", "", "", "", "",
            mime_type,
        ];
        let signature = self.sign(&text.join("\n"))?;
        let mut query = vec![
            ("sv".into(), VERSION.into()),
            ("st".into(), from.into()),
            ("se".into(), until.into()),
            ("sr".into(), "b".into()),
            ("sp".into(), permission.into()),
            ("sig".into(), signature.into()),
        ];
        if !mime_type.is_empty() {
            query.push(("rsct".into(), mime_type.into()));
        }
        Ok(encode_query(query))
    }
}
