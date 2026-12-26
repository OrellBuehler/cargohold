use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use bytes::Bytes;
use cargohold_contracts::{FileContent, Value, json};
use graviola::signing::rsa::{KeySize, SigningKey};
use http::{Method, StatusCode};
use jiff::Timestamp;
use tokio::runtime::Runtime;

use super::{
    Acl, GcsConfig, ServiceAccount,
    bucket::Bucket,
    credentials::{assertion, read_key},
};
use crate::service::{Asked, Reply, Requests, reply, serve};

#[derive(Default)]
struct State {
    address: String,
    fails_acl: bool,
    objects: BTreeMap<String, (Bytes, String)>,
    pending: (String, Vec<u8>, String),
}

#[derive(Clone, Default)]
struct Service(Arc<Mutex<State>>);

fn answer(value: Value) -> Reply {
    reply(200, &[], value.to_string())
}

fn refuse(status: u16, reason: &str) -> Reply {
    let error = json!({ "errors": [{ "reason": reason }], "message": "Refused" });
    reply(status, &[], json!({ "error": error }).to_string())
}

impl State {
    fn describe(&self, key: &str) -> Reply {
        match self.objects.get(key) {
            Some((data, kind)) => answer(json!({
                "contentType": kind,
                "generation": "7",
                "size": data.len().to_string(),
            })),
            None => refuse(404, "notFound"),
        }
    }

    fn upload(&mut self, asked: &Asked) -> Reply {
        let key = asked.query["name"].clone();
        if asked.query["uploadType"] == "resumable" {
            let kind = asked.header("x-upload-content-type").unwrap();
            self.pending = (key, Vec::new(), kind.into());
            let place = format!("{}/session", self.address);
            return reply(200, &[("location", &place)], "");
        }
        let kind = asked.header("content-type").unwrap().into();
        self.objects.insert(key, (asked.body.clone(), kind));
        answer(json!({}))
    }

    fn continue_upload(&mut self, asked: &Asked) -> Reply {
        let (key, data, kind) = &mut self.pending;
        let range = asked.header("content-range").unwrap();
        let (range, size) = range[6..].split_once('/').unwrap();
        assert!(range.starts_with(&format!("{}-", data.len())));
        data.extend_from_slice(&asked.body);
        if data.len().to_string() != size {
            return reply(308, &[], "");
        }
        let object = (std::mem::take(data).into(), kind.clone());
        self.objects.insert(key.clone(), object);
        answer(json!({}))
    }

    fn rewrite(&mut self, from: &str, to: &str, asked: &Asked) -> Reply {
        assert_eq!(asked.query["ifGenerationMatch"], "0");
        if !asked.query.contains_key("rewriteToken") {
            return answer(json!({ "done": false, "rewriteToken": "more" }));
        }
        let object = self.objects[from].clone();
        self.objects.insert(to.into(), object);
        answer(json!({ "done": true, "resource": { "generation": "7" } }))
    }

    fn answer(&mut self, asked: Asked) -> Reply {
        if asked.path == "/session" {
            return self.continue_upload(&asked);
        }
        if asked.path.starts_with("/upload/storage/v1/b/missing/") {
            return refuse(404, "notFound");
        }
        if asked.path.starts_with("/upload/") {
            return self.upload(&asked);
        }
        let path = asked.path.strip_prefix("/storage/v1/b/files/o/").unwrap();
        let path = path.replace("%2F", "/");
        if let Some((from, to)) = path.split_once("/rewriteTo/b/files/o/") {
            return self.rewrite(from, to, &asked);
        }
        match asked.method {
            Method::GET => self.describe(&path),
            Method::DELETE => match self.objects.remove(&path) {
                Some(_) => reply(204, &[], ""),
                None => refuse(404, "notFound"),
            },
            _ if self.fails_acl => refuse(400, "invalid"),
            _ => answer(json!({})),
        }
    }
}

impl Service {
    async fn start(&self) -> (Bucket, Requests) {
        let service = self.clone();
        let (address, requests) = serve(move |asked| service.0.lock().unwrap().answer(asked)).await;
        self.0.lock().unwrap().address = address.clone();
        let config = GcsConfig::new().api_endpoint(address);
        (Bucket::new("files".into(), config), requests)
    }

    fn read(&self, key: &str) -> Option<Bytes> {
        let state = self.0.lock().unwrap();
        state.objects.get(key).map(|(data, _)| data.clone())
    }
}

fn run(test: impl Future) {
    Runtime::new().unwrap().block_on(test);
}

fn new_key() -> SigningKey {
    SigningKey::generate(KeySize::Rsa2048).unwrap()
}

fn pem_of(key: &SigningKey) -> String {
    use base64::prelude::BASE64_STANDARD;
    let mut data = vec![0; 4096];
    let data = BASE64_STANDARD.encode(key.to_pkcs8_der(&mut data).unwrap());
    let lines = data.as_bytes().chunks(64);
    let lines: Vec<_> = lines
        .map(|line| std::str::from_utf8(line).unwrap())
        .collect();
    format!(
        "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
        lines.join("\n")
    )
}

#[test]
fn files_are_stored_at_once_or_in_parts() {
    run(async {
        let service = Service::default();
        let (bucket, requests) = service.start().await;
        let small = FileContent::Bytes("small".into());
        bucket
            .upload("a/small.txt", small, "text/plain")
            .await
            .unwrap();
        assert_eq!(service.read("a/small.txt").unwrap(), "small");
        assert_eq!(requests.take().len(), 1);

        let large: Bytes = (0..100 * 1024 * 1024).map(|byte| byte as u8).collect();
        let content = FileContent::Bytes(large.clone());
        bucket.upload("large", content, "video/mp4").await.unwrap();
        assert!(service.read("large").unwrap() == large);
        assert_eq!(requests.take().len(), 4);

        bucket.delete("large", None).await.unwrap();
        bucket.delete("large", None).await.unwrap();
        assert!(service.read("large").is_none());

        let address = service.0.lock().unwrap().address.clone();
        let missing = Bucket::new("missing".into(), GcsConfig::new().api_endpoint(address));
        for content in [Bytes::from("small"), large] {
            let content = FileContent::Bytes(content);
            let error = missing.upload("a", content, "text/plain").await;
            let error = error.unwrap_err();
            assert_eq!(error.status, StatusCode::NOT_FOUND);
            assert_eq!(error.message, "Request failed with status code 404");
        }
    });
}

#[test]
fn a_copy_keeps_its_source_and_overwrites_nothing() {
    run(async {
        let service = Service::default();
        let (bucket, _) = service.start().await;
        let store = |key, text: &'static str| {
            bucket.upload(key, FileContent::Bytes(text.into()), "text/plain")
        };
        store("source", "source").await.unwrap();
        bucket.copy("source", "folder/copy", None).await.unwrap();
        assert_eq!(service.read("folder/copy").unwrap(), "source");
        assert_eq!(service.read("source").unwrap(), "source");

        store("taken", "other").await.unwrap();
        let error = bucket.copy("source", "taken", None).await.unwrap_err();
        assert_eq!(error.status, StatusCode::CONFLICT);
        assert_eq!(service.read("taken").unwrap(), "other");
        assert!(bucket.copy("source", "source", None).await.is_err());
        assert!(bucket.copy("missing", "new", None).await.is_err());

        service.0.lock().unwrap().fails_acl = true;
        let copied = bucket.copy("source", "public", Some(Acl::Public)).await;
        assert_eq!(copied.unwrap_err().name, "invalid");
        assert!(service.read("public").is_none());
    });
}

#[test]
fn addresses_for_uploads_are_signed_with_the_key_of_the_account() {
    run(async {
        let key = new_key();
        let account = ServiceAccount::new("signer@test.example", pem_of(&key));
        let bucket = Bucket::new("files".into(), GcsConfig::new().credentials(account));
        let headers = [("x-goog-if-generation-match", "0")];
        let at: Timestamp = "2026-01-02T03:04:05Z".parse().unwrap();
        let url = bucket.presign_at(at, "a b/c.png", &headers, 60).await;
        let url = url.unwrap().to_string();
        let (address, signature) = url.split_once("&X-Goog-Signature=").unwrap();
        assert_eq!(
            address,
            "https://storage.googleapis.com/files/a%20b/c.png\
             ?X-Goog-Algorithm=GOOG4-RSA-SHA256\
             &X-Goog-Credential=signer%40test.example%2F20260102%2Fauto%2Fstorage%2Fgoog4_request\
             &X-Goog-Date=20260102T030405Z&X-Goog-Expires=60\
             &X-Goog-SignedHeaders=host%3Bx-goog-if-generation-match"
        );
        assert_eq!(signature.len(), 512);
    });
}

#[test]
fn tokens_are_asked_for_with_a_signed_claim() {
    let key = new_key();
    let account = ServiceAccount::new("signer@test.example", pem_of(&key));
    let text = assertion(&account, Timestamp::UNIX_EPOCH).unwrap();
    let (claims, signature) = text.rsplit_once('.').unwrap();
    let signature = BASE64_URL_SAFE_NO_PAD.decode(signature).unwrap();
    let public = key.public_key();
    assert!(
        public
            .verify_pkcs1_sha256(&signature, claims.as_bytes())
            .is_ok()
    );
    let claims = claims.split_once('.').unwrap().1;
    let claims = BASE64_URL_SAFE_NO_PAD.decode(claims).unwrap();
    let claims: Value = serde_json::from_slice(&claims).unwrap();
    assert_eq!(claims["iss"], "signer@test.example");
    assert_eq!(claims["exp"], 3600);
    assert!(read_key("nothing").is_err());
}
