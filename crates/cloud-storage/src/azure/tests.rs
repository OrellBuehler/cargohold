use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use bytes::Bytes;
use cargohold_contracts::FileContent;
use http::{Method, StatusCode};
use tokio::runtime::Runtime;

use super::{
    ContainerAccess,
    account::{Access, Account},
    container::Container,
    copy::copy,
};
use crate::{
    service::{Asked, Reply, Requests, reply, serve},
    xml,
};

type Headers = Vec<(String, String)>;

#[derive(Default)]
struct State {
    blobs: BTreeMap<String, (Bytes, Headers)>,
    blocks: BTreeMap<String, Bytes>,
    access: Option<String>,
    is_created: bool,
    shows_wrong_size: bool,
}

#[derive(Clone, Default)]
struct Service(Arc<Mutex<State>>);

fn refuse(status: u16, code: &str) -> Reply {
    let body = format!("<Error><Code>{code}</Code><Message>Refused</Message></Error>");
    reply(status, &[("x-ms-error-code", code)], body)
}

fn kept(asked: &Asked) -> Headers {
    let headers = asked.headers.iter();
    let headers = headers.filter(|(name, _)| {
        let name = name.as_str();
        name.starts_with("x-ms-blob-content")
            || name.starts_with("x-ms-meta-")
            || name == "x-ms-tags"
    });
    headers
        .map(|(name, value)| (name.as_str().into(), value.to_str().unwrap().into()))
        .collect()
}

impl State {
    fn read(&self, key: &str, asked: &Asked) -> Reply {
        let Some((data, headers)) = self.blobs.get(key) else {
            return refuse(404, "BlobNotFound");
        };
        let headers = headers.iter();
        let headers = headers.map(|(name, value)| {
            let name = name.strip_prefix("x-ms-blob-").unwrap_or(name);
            (name, value.as_str())
        });
        let mut headers: Vec<_> = headers.collect();
        headers.push(("etag", "\"one\""));
        if self.shows_wrong_size && key == "copy" {
            headers.push(("content-length", "1"));
        }
        let data = match asked.header("x-ms-range") {
            Some(range) => {
                assert_eq!(asked.header("if-match"), Some("\"one\""));
                let (start, end) = range[6..].split_once('-').unwrap();
                data.slice(start.parse::<usize>().unwrap()..=end.parse().unwrap())
            }
            None => data.clone(),
        };
        reply(200, &headers, data)
    }

    fn put(&mut self, key: &str, asked: &Asked) -> Reply {
        let is_taken = self.blobs.contains_key(key);
        if asked.header("if-none-match") == Some("*") && is_taken {
            return refuse(409, "BlobAlreadyExists");
        }
        let data = match asked.query.get("comp").map(String::as_str) {
            Some("block") => {
                let id = asked.query["blockid"].clone();
                self.blocks.insert(id, asked.body.clone());
                return reply(201, &[], "");
            }
            Some("blocklist") => {
                let list = std::str::from_utf8(&asked.body).unwrap();
                let ids = xml::all(list, "Latest").into_iter();
                let blocks = ids.flat_map(|id| self.blocks.remove(id).unwrap());
                blocks.collect()
            }
            _ => {
                assert_eq!(asked.header("x-ms-blob-type"), Some("BlockBlob"));
                asked.body.clone()
            }
        };
        self.blobs.insert(key.into(), (data, kept(asked)));
        reply(201, &[("etag", "\"one\"")], "")
    }

    fn answer(&mut self, asked: Asked) -> Reply {
        let authorization = asked.header("authorization").unwrap();
        assert!(authorization.starts_with("SharedKey files:"));
        if asked.query.contains_key("restype") {
            self.access = asked.header("x-ms-blob-public-access").map(Into::into);
            return match std::mem::replace(&mut self.is_created, true) {
                true => refuse(409, "ContainerAlreadyExists"),
                false => reply(201, &[], ""),
            };
        }
        let key = asked.path.strip_prefix("/media/").unwrap();
        match asked.method {
            Method::PUT => self.put(key, &asked),
            Method::DELETE => match self.blobs.remove(key) {
                Some(_) => reply(202, &[], ""),
                None => refuse(404, "BlobNotFound"),
            },
            _ if asked.query.contains_key("comp") => {
                let tag = "<Tag><Key>kind</Key><Value>a &amp; b</Value></Tag>";
                reply(200, &[], format!("<Tags><TagSet>{tag}</TagSet></Tags>"))
            }
            _ => self.read(key, &asked),
        }
    }
}

impl Service {
    async fn start(&self) -> (Arc<Container>, Requests) {
        let service = self.clone();
        let (address, requests) = serve(move |asked| service.0.lock().unwrap().answer(asked)).await;
        let connection =
            format!("AccountName=files;AccountKey=YSBrZXkgZm9yIHRlc3Rz;BlobEndpoint={address}/");
        (
            Arc::new(Container::new("media".into(), connection)),
            requests,
        )
    }

    fn read(&self, key: &str) -> Option<(Bytes, Headers)> {
        self.0.lock().unwrap().blobs.get(key).cloned()
    }

    fn write(&self, key: &str, data: impl Into<Bytes>, headers: &[(&str, &str)]) {
        let headers = headers.iter();
        let headers = headers.map(|(name, value)| ((*name).into(), (*value).into()));
        let blob = (data.into(), headers.collect());
        self.0.lock().unwrap().blobs.insert(key.into(), blob);
    }
}

fn run(test: impl Future) {
    Runtime::new().unwrap().block_on(test);
}

fn bytes(megabytes: usize) -> Bytes {
    let bytes = 0..megabytes * 1024 * 1024;
    bytes.map(|byte| (byte / 1000) as u8).collect()
}

#[test]
fn connection_strings_name_the_account_and_its_address() {
    let key = "AccountKey=YSBrZXkgZm9yIHRlc3Rz";
    let suffix = "EndpointSuffix=core.chinacloudapi.cn";
    for (connection, endpoint) in [
        (
            format!("DefaultEndpointsProtocol=https;AccountName=files;{key};{suffix}"),
            "https://files.blob.core.chinacloudapi.cn",
        ),
        (
            format!("AccountName=files;{key}"),
            "https://files.blob.core.windows.net",
        ),
        (
            "UseDevelopmentStorage=true;".into(),
            "http://127.0.0.1:10000/devstoreaccount1",
        ),
        (
            "BlobEndpoint=https://a.test/;SharedAccessSignature=sv=1&sig=a%3D".into(),
            "https://a.test",
        ),
    ] {
        assert_eq!(Account::read(&connection).unwrap().endpoint, endpoint);
    }
    for connection in ["", "AccountName=files", "AccountName=files;AccountKey=*"] {
        assert!(Account::read(connection).is_err());
    }
}

#[test]
fn addresses_for_uploads_are_signed_like_by_the_library_of_azure() {
    let account = Account::read("AccountName=files;AccountKey=YSBrZXkgZm9yIHRlc3Rz").unwrap();
    let Access::Key(key) = account.access else {
        panic!("The connection string has a key");
    };
    let from = "2026-01-02T03:04:05Z".parse().unwrap();
    let until = "2026-01-02T06:04:05Z".parse().unwrap();
    let signature = key.blob_signature("media/a folder/ü (1).png", "c", "image/png", (from, until));
    let signature = signature.unwrap();
    let pairs: Vec<_> = signature.split('&').collect();
    let expected = [
        "rsct=image%2Fpng",
        "se=2026-01-02T06%3A04%3A05Z",
        "sig=iBz68Z70%2BdnkYnVtAvjPyEFavmVFgNuJgfaWcL%2B%2B0CY%3D",
        "sp=c",
        "sr=b",
        "st=2026-01-02T03%3A04%3A05Z",
        "sv=2026-04-06",
    ];
    assert_eq!(pairs, expected);
}

#[test]
fn large_files_are_stored_in_blocks() {
    run(async {
        let service = Service::default();
        let (container, requests) = service.start().await;
        let store = |key, data| container.upload(key, FileContent::Bytes(data), "video/mp4");
        let large = bytes(60);
        store("large", large.clone()).await.unwrap();
        let (data, headers) = service.read("large").unwrap();
        assert!(data == large);
        let kind = ("x-ms-blob-content-type".to_owned(), "video/mp4".to_owned());
        assert_eq!(headers, [kind]);
        assert_eq!(requests.take().len(), 5);

        store("small", "small".into()).await.unwrap();
        assert_eq!(service.read("small").unwrap().0, "small");
        assert_eq!(requests.take(), ["PUT /media/small"]);

        container.delete("small", None).await.unwrap();
        container.delete("small", None).await.unwrap();
        assert!(service.read("small").is_none());
    });
}

#[test]
fn a_copy_keeps_its_source_and_overwrites_nothing() {
    run(async {
        let service = Service::default();
        let (container, _) = service.start().await;
        let source = bytes(20);
        let headers = [
            ("x-ms-blob-content-type", "text/plain"),
            ("x-ms-meta-owner", "me"),
        ];
        service.write("source", source.clone(), &headers);
        copy(&container, "source", "copy").await.unwrap();
        let (data, copied) = service.read("copy").unwrap();
        assert!(data == source);
        let copied: BTreeMap<_, _> = copied.into_iter().collect();
        assert_eq!(copied["x-ms-blob-content-type"], "text/plain");
        assert_eq!(copied["x-ms-meta-owner"], "me");
        assert_eq!(copied["x-ms-tags"], "kind=a%20%26%20b");
        assert!(service.read("source").is_some());

        service.write("taken", "other", &[]);
        let error = copy(&container, "source", "taken").await.unwrap_err();
        assert_eq!(error.status, StatusCode::CONFLICT);
        assert_eq!(service.read("taken").unwrap().0, "other");
        assert!(copy(&container, "source", "source").await.is_err());
        assert!(copy(&container, "missing", "new").await.is_err());

        service.0.lock().unwrap().blobs.remove("copy");
        service.0.lock().unwrap().shows_wrong_size = true;
        assert!(copy(&container, "source", "copy").await.is_err());
        assert!(service.read("copy").is_none());
    });
}

#[test]
fn a_container_is_created_once() {
    run(async {
        for (access, expected) in [
            (ContainerAccess::Private, None),
            (ContainerAccess::Blob, Some("blob")),
        ] {
            let service = Service::default();
            let (container, _) = service.start().await;
            container.create(access).await.unwrap();
            container.create(access).await.unwrap();
            let state = service.0.lock().unwrap();
            assert!(state.is_created);
            assert_eq!(state.access.as_deref(), expected);
        }
    });
}
