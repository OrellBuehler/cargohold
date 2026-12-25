use std::{borrow::Cow, collections::BTreeMap};

use cargohold_contracts::{Result, Secret};
use hmac::{Hmac, KeyInit, Mac};
use http::{HeaderMap, HeaderName, HeaderValue, Method, header::AUTHORIZATION};
use jiff::Timestamp;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use sha2::{Digest, Sha256};
use url::{Position, Url};

pub const UNSIGNED: &str = "UNSIGNED-PAYLOAD";
const RESERVED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credentials {
    pub access_key_id: String,
    pub secret_access_key: Secret,
    pub session_token: Option<Secret>,
}

impl Credentials {
    pub fn new(access_key_id: impl Into<String>, secret_access_key: impl Into<Secret>) -> Self {
        Self {
            access_key_id: access_key_id.into(),
            secret_access_key: secret_access_key.into(),
            session_token: None,
        }
    }

    pub fn session_token(mut self, token: impl Into<Secret>) -> Self {
        self.session_token = Some(token.into());
        self
    }
}

pub fn encode(text: &str) -> String {
    utf8_percent_encode(text, RESERVED).to_string()
}

pub fn encode_path(key: &str) -> String {
    key.split('/').map(encode).collect::<Vec<_>>().join("/")
}

pub fn encode_query<'a>(pairs: impl IntoIterator<Item = (Cow<'a, str>, Cow<'a, str>)>) -> String {
    let pairs = pairs.into_iter();
    let mut pairs: Vec<_> = pairs
        .map(|(name, value)| format!("{}={}", encode(&name), encode(&value)))
        .collect();
    pairs.sort_unstable();
    pairs.join("&")
}

pub fn hash(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn mac(key: &[u8], message: &str) -> Result<Vec<u8>> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key)?;
    mac.update(message.as_bytes());
    Ok(mac.finalize().into_bytes().to_vec())
}

fn host(url: &Url) -> &str {
    &url[Position::BeforeHost..Position::AfterPort]
}

pub struct Signer<'a> {
    pub at: Timestamp,
    pub credentials: &'a Credentials,
    pub region: &'a str,
}

struct Signature {
    names: String,
    signature: String,
}

impl Signer<'_> {
    fn time(&self) -> String {
        self.at.strftime("%Y%m%dT%H%M%SZ").to_string()
    }

    fn scope(&self) -> String {
        let day = self.at.strftime("%Y%m%d");
        format!("{day}/{}/s3/aws4_request", self.region)
    }

    fn sign(
        &self,
        method: &Method,
        url: &Url,
        headers: &BTreeMap<String, String>,
        payload: &str,
    ) -> Result<Signature> {
        let names: Vec<_> = headers.keys().map(String::as_str).collect();
        let names = names.join(";");
        let lines: String = headers
            .iter()
            .map(|(name, value)| {
                let words: Vec<_> = value.split_whitespace().collect();
                format!("{name}:{}\n", words.join(" "))
            })
            .collect();
        let query = encode_query(url.query_pairs());
        let path = url.path();
        let request = format!("{method}\n{path}\n{query}\n{lines}\n{names}\n{payload}");
        let scope = self.scope();
        let text = format!(
            "AWS4-HMAC-SHA256\n{}\n{scope}\n{}",
            self.time(),
            hash(request.as_bytes())
        );
        let mut key = format!("AWS4{}", self.credentials.secret_access_key.0).into_bytes();
        for part in scope.split('/') {
            key = mac(&key, part)?;
        }
        Ok(Signature {
            names,
            signature: hex(&mac(&key, &text)?),
        })
    }

    pub fn authorize(
        &self,
        method: &Method,
        url: &Url,
        headers: &mut HeaderMap,
        payload: &str,
    ) -> Result<()> {
        let mut own = vec![
            ("x-amz-date", self.time()),
            ("x-amz-content-sha256", payload.into()),
        ];
        let token = self.credentials.session_token.as_ref();
        own.extend(token.map(|token| ("x-amz-security-token", token.0.clone())));
        for (name, value) in own {
            headers.insert(HeaderName::from_static(name), value.try_into()?);
        }
        let mut signed = BTreeMap::from([("host".to_owned(), host(url).to_owned())]);
        for (name, value) in &*headers {
            signed.insert(name.as_str().into(), value.to_str()?.into());
        }
        let Signature { names, signature } = self.sign(method, url, &signed, payload)?;
        let authorization = format!(
            "AWS4-HMAC-SHA256 Credential={}/{}, SignedHeaders={names}, Signature={signature}",
            self.credentials.access_key_id,
            self.scope()
        );
        headers.insert(AUTHORIZATION, HeaderValue::try_from(authorization)?);
        Ok(())
    }

    pub fn presign(
        &self,
        method: &Method,
        mut url: Url,
        headers: &[(&str, String)],
        expires_in: u64,
    ) -> Result<Url> {
        let headers = headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.clone()));
        let mut signed: BTreeMap<_, _> = headers.collect();
        signed.insert("host".into(), host(&url).into());
        let names: Vec<_> = signed.keys().map(String::as_str).collect();
        let credential = format!("{}/{}", self.credentials.access_key_id, self.scope());
        let mut pairs: Vec<(Cow<'_, str>, Cow<'_, str>)> = vec![
            ("X-Amz-Algorithm".into(), "AWS4-HMAC-SHA256".into()),
            ("X-Amz-Credential".into(), credential.into()),
            ("X-Amz-Date".into(), self.time().into()),
            ("X-Amz-Expires".into(), expires_in.to_string().into()),
            ("X-Amz-SignedHeaders".into(), names.join(";").into()),
        ];
        if let Some(token) = &self.credentials.session_token {
            pairs.push(("X-Amz-Security-Token".into(), token.0.as_str().into()));
        }
        let query = encode_query(url.query_pairs().chain(pairs));
        url.set_query(Some(&query));
        let Signature { signature, .. } = self.sign(method, &url, &signed, UNSIGNED)?;
        url.set_query(Some(&format!("{query}&X-Amz-Signature={signature}")));
        Ok(url)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";

    fn signer(credentials: &Credentials) -> Signer<'_> {
        Signer {
            at: "2013-05-24T00:00:00Z".parse().unwrap(),
            credentials,
            region: "us-east-1",
        }
    }

    #[test]
    fn requests_are_signed_like_in_the_documentation_of_s3() {
        let credentials = Credentials::new("AKIAIOSFODNN7EXAMPLE", SECRET);
        let signer = signer(&credentials);
        let base = "https://examplebucket.s3.amazonaws.com/";
        let empty = hash(b"");
        let text = b"Welcome to Amazon S3.";
        for (method, path, headers, payload, signature) in [
            (
                Method::GET,
                "test.txt",
                vec![("range", "bytes=0-9")],
                empty.clone(),
                "f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41",
            ),
            (
                Method::PUT,
                "test%24file.text",
                vec![
                    ("date", "Fri, 24 May 2013 00:00:00 GMT"),
                    ("x-amz-storage-class", "REDUCED_REDUNDANCY"),
                ],
                hash(text),
                "98ad721746da40c64f1a55b78f14c238d841ea1380cd77a1b5971af0ece108bd",
            ),
            (
                Method::GET,
                "?lifecycle",
                vec![],
                empty.clone(),
                "fea454ca298b7da1c68078a5d1bdbfbbe0d65c699e0f91ac7a200a0136783543",
            ),
            (
                Method::GET,
                "?max-keys=2&prefix=J",
                vec![],
                empty,
                "34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7",
            ),
        ] {
            let url = Url::parse(&format!("{base}{path}")).unwrap();
            let mut map = HeaderMap::new();
            for (name, value) in headers {
                map.insert(name, HeaderValue::from_static(value));
            }
            signer.authorize(&method, &url, &mut map, &payload).unwrap();
            let found = map[AUTHORIZATION].to_str().unwrap();
            assert!(
                found.ends_with(&format!("Signature={signature}")),
                "{path}: {found}"
            );
        }
    }

    #[test]
    fn addresses_are_signed_like_in_the_documentation_of_s3() {
        let credentials = Credentials::new("AKIAIOSFODNN7EXAMPLE", SECRET);
        let url = Url::parse("https://examplebucket.s3.amazonaws.com/test.txt").unwrap();
        let signed = signer(&credentials).presign(&Method::GET, url, &[], 86400);
        let expected = "https://examplebucket.s3.amazonaws.com/test.txt\
            ?X-Amz-Algorithm=AWS4-HMAC-SHA256\
            &X-Amz-Credential=AKIAIOSFODNN7EXAMPLE%2F20130524%2Fus-east-1%2Fs3%2Faws4_request\
            &X-Amz-Date=20130524T000000Z&X-Amz-Expires=86400&X-Amz-SignedHeaders=host\
            &X-Amz-Signature=\
            aeeed9bbccd4d02ee5c0109b86d86835f995330da4c265957d157751f604d404";
        assert_eq!(signed.unwrap().as_str(), expected);
    }

    #[test]
    fn names_are_encoded_once() {
        assert_eq!(
            encode_path("a b/ü'(1)*.png"),
            "a%20b/%C3%BC%27%281%29%2A.png"
        );
        let url = Url::parse("https://a.test/a%20b/%27%281%29.png").unwrap();
        assert_eq!(url.path(), "/a%20b/%27%281%29.png");
    }
}
