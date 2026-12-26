use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use bytes::Bytes;
use cargohold_contracts::FileContent;
use http::{Method, StatusCode};
use tokio::runtime::Runtime;

use super::{
    Acl, Credentials, S3Config,
    bucket::{Bucket, Call, size_of},
    copy::{copy, copy_all_parts},
    upload::upload,
};
use crate::{
    canonical::hash,
    service::{Asked, Reply, Requests, reply, serve},
    xml,
};

#[derive(Clone, Default)]
struct Object {
    data: Bytes,
    headers: Vec<(String, String)>,
}

#[derive(Default)]
struct State {
    fails_part: Option<u64>,
    objects: BTreeMap<String, Object>,
    shows_wrong_size: bool,
    uploads: BTreeMap<String, (Object, BTreeMap<u64, Bytes>)>,
}

#[derive(Clone, Default)]
struct Service(Arc<Mutex<State>>);

fn etag_of(data: &Bytes) -> String {
    format!("\"{}\"", &hash(data)[..8])
}

fn kept(asked: &Asked) -> Vec<(String, String)> {
    let headers = asked.headers.iter();
    let headers = headers.filter(|(name, _)| {
        let name = name.as_str();
        [
            "cache-control",
            "content-type",
            "x-amz-acl",
            "x-amz-tagging",
        ]
        .contains(&name)
            || name.starts_with("x-amz-meta-")
    });
    headers
        .map(|(name, value)| (name.as_str().into(), value.to_str().unwrap().into()))
        .collect()
}

fn refuse(status: u16, code: &str) -> Reply {
    let body = format!("<Error><Code>{code}</Code><Message>Refused</Message></Error>");
    reply(status, &[], body)
}

impl State {
    fn source(&self, asked: &Asked) -> Option<Object> {
        let source = asked.header("x-amz-copy-source")?;
        let object = self.objects.get(source.strip_prefix("files/")?)?;
        let expected = asked.header("x-amz-copy-source-if-match")?;
        (etag_of(&object.data) == expected).then(|| object.clone())
    }

    fn put_part(&mut self, id: &str, asked: &Asked) -> Reply {
        let number = asked.query["partNumber"].parse().unwrap();
        if self.fails_part == Some(number) {
            return refuse(400, "InvalidPart");
        }
        let data = match asked.header("x-amz-copy-source-range") {
            Some(range) => {
                let (start, end) = range[6..].split_once('-').unwrap();
                let (start, end): (usize, usize) = (start.parse().unwrap(), end.parse().unwrap());
                self.source(asked).unwrap().data.slice(start..=end)
            }
            None => asked.body.clone(),
        };
        let etag = etag_of(&data);
        self.uploads.get_mut(id).unwrap().1.insert(number, data);
        let body = format!("<CopyPartResult><ETag>{etag}</ETag></CopyPartResult>");
        reply(200, &[("etag", &etag)], body)
    }

    fn complete(&mut self, id: &str, key: &str, asked: &Asked) -> Reply {
        let (mut object, parts) = self.uploads.remove(id).unwrap();
        let text = std::str::from_utf8(&asked.body).unwrap();
        let listed: Vec<_> = xml::all(text, "Part")
            .into_iter()
            .map(|part| xml::text(part, "ETag").unwrap())
            .collect();
        assert_eq!(listed, parts.values().map(etag_of).collect::<Vec<_>>());
        object.data = parts.into_values().flatten().collect();
        let etag = etag_of(&object.data);
        self.objects.insert(key.into(), object);
        reply(200, &[], format!("<Result><ETag>{etag}</ETag></Result>"))
    }

    fn put(&mut self, key: &str, asked: &Asked) -> Reply {
        if asked.header("if-none-match") == Some("*") && self.objects.contains_key(key) {
            return refuse(412, "PreconditionFailed");
        }
        let object = match asked.header("x-amz-copy-source") {
            Some(_) => self.source(asked).unwrap(),
            None => Object {
                data: asked.body.clone(),
                headers: kept(asked),
            },
        };
        let etag = etag_of(&object.data);
        self.objects.insert(key.into(), object);
        let body = format!("<CopyObjectResult><ETag>{etag}</ETag></CopyObjectResult>");
        reply(200, &[("etag", &etag)], body)
    }

    fn head(&self, key: &str) -> Reply {
        let Some(object) = self.objects.get(key) else {
            return reply(404, &[], "");
        };
        let etag = etag_of(&object.data);
        let headers = object.headers.iter();
        let mut headers: Vec<_> = headers.map(|(name, value)| (&**name, &**value)).collect();
        headers.push(("etag", &etag));
        if self.shows_wrong_size && key == "copy" {
            headers.push(("content-length", "1"));
        }
        reply(200, &headers, object.data.clone())
    }

    fn answer(&mut self, asked: Asked) -> Reply {
        assert!(asked.header("authorization").is_some());
        let key = asked.path.strip_prefix("/files/").unwrap();
        let id = asked.query.get("uploadId");
        match (&asked.method, id) {
            (&Method::HEAD, _) => self.head(key),
            (&Method::GET, _) if asked.query.contains_key("tagging") => {
                let tag = "<Tag><Key>kind</Key><Value>a&amp;b</Value></Tag>";
                reply(
                    200,
                    &[],
                    format!("<Tagging><TagSet>{tag}</TagSet></Tagging>"),
                )
            }
            (&Method::PUT, Some(id)) => self.put_part(id, &asked),
            (&Method::PUT, None) => self.put(key, &asked),
            (&Method::POST, Some(id)) => self.complete(id, key, &asked),
            (&Method::POST, None) => {
                let object = Object {
                    headers: kept(&asked),
                    ..Object::default()
                };
                self.uploads.insert("one".into(), (object, BTreeMap::new()));
                reply(200, &[], "<Result><UploadId>one</UploadId></Result>")
            }
            (&Method::DELETE, Some(id)) => {
                self.uploads.remove(id);
                reply(204, &[], "")
            }
            (&Method::DELETE, None) => {
                self.objects.remove(key);
                reply(204, &[], "")
            }
            _ => refuse(405, "MethodNotAllowed"),
        }
    }
}

impl Service {
    async fn start(&self) -> (Arc<Bucket>, Requests) {
        let service = self.clone();
        let (address, requests) = serve(move |asked| service.0.lock().unwrap().answer(asked)).await;
        let config = S3Config::new()
            .credentials(Credentials::new("id", "secret"))
            .endpoint(address)
            .force_path_style(true)
            .region("eu-central-2");
        (Arc::new(Bucket::new("files".into(), config)), requests)
    }

    fn read(&self, key: &str) -> Option<Object> {
        self.0.lock().unwrap().objects.get(key).cloned()
    }

    fn write(&self, key: &str, data: &'static str, headers: &[(&str, &str)]) {
        let headers = headers.iter();
        let object = Object {
            data: data.into(),
            headers: headers
                .map(|(name, value)| ((*name).into(), (*value).into()))
                .collect(),
        };
        self.0.lock().unwrap().objects.insert(key.into(), object);
    }
}

fn run(test: impl Future) {
    Runtime::new().unwrap().block_on(test);
}

#[test]
fn large_files_are_stored_in_parts() {
    run(async {
        let service = Service::default();
        let (bucket, requests) = service.start().await;
        let large: Bytes = (0..120 * 1024 * 1024).map(|byte| byte as u8).collect();
        let content = FileContent::Bytes(large.clone());
        let store =
            |key, content| upload(&bucket, key, content, "video/mp4", Some(Acl::PublicRead));
        store("large", content.clone()).await.unwrap();
        let stored = service.read("large").unwrap();
        assert!(stored.data == large);
        let headers = [("content-type", "video/mp4"), ("x-amz-acl", "public-read")];
        let headers = headers.map(|(name, value)| (name.to_owned(), value.to_owned()));
        assert_eq!(stored.headers, headers);
        assert_eq!(requests.take().len(), 5);

        store("small", FileContent::Bytes("small".into()))
            .await
            .unwrap();
        assert_eq!(service.read("small").unwrap().data, "small");
        assert_eq!(requests.take(), ["PUT /files/small"]);

        service.0.lock().unwrap().fails_part = Some(2);
        let error = store("broken", content).await.unwrap_err();
        assert!(error.to_string().contains("InvalidPart"), "{error}");
        assert!(service.read("broken").is_none());
        assert!(service.0.lock().unwrap().uploads.is_empty());
    });
}

#[test]
fn a_copy_keeps_its_source_and_overwrites_nothing() {
    run(async {
        let service = Service::default();
        let (bucket, _) = service.start().await;
        service.write("source", "source", &[]);
        copy(&bucket, "source", "copy", None).await.unwrap();
        assert_eq!(service.read("copy").unwrap().data, "source");
        assert_eq!(service.read("source").unwrap().data, "source");

        service.write("taken", "other", &[]);
        let error = copy(&bucket, "source", "taken", None).await.unwrap_err();
        assert_eq!(error.status, StatusCode::PRECONDITION_FAILED);
        assert_eq!(service.read("taken").unwrap().data, "other");
        assert!(copy(&bucket, "source", "source", None).await.is_err());
        assert!(copy(&bucket, "missing", "new", None).await.is_err());
    });
}

#[test]
fn a_copy_of_the_wrong_length_is_removed() {
    run(async {
        let service = Service::default();
        let (bucket, _) = service.start().await;
        service.write("source", "source", &[]);
        service.0.lock().unwrap().shows_wrong_size = true;
        assert!(copy(&bucket, "source", "copy", None).await.is_err());
        assert!(service.read("copy").is_none());
        assert!(service.read("source").is_some());
    });
}

#[test]
fn a_copy_in_parts_keeps_headers_metadata_and_tags() {
    run(async {
        let service = Service::default();
        let (bucket, _) = service.start().await;
        let headers = [("cache-control", "no-store"), ("x-amz-meta-owner", "me")];
        service.write("source", "a long source", &headers);
        copy_all_parts(&bucket, "source", "copy").await.unwrap();
        let copied = service.read("copy").unwrap();
        assert_eq!(copied.data, "a long source");
        let find = |name: &str| {
            let mut headers = copied.headers.iter();
            headers
                .find(|header| header.0 == name)
                .map(|header| &*header.1)
        };
        assert_eq!(find("cache-control"), Some("no-store"));
        assert_eq!(find("x-amz-meta-owner"), Some("me"));
        assert_eq!(find("x-amz-tagging"), Some("kind=a%26b"));
    });
}

#[test]
fn answers_with_an_error_name_its_code() {
    run(async {
        let service = Service::default();
        let (bucket, _) = service.start().await;
        let error = bucket.call(Call::new(Method::PATCH, "a")).await;
        let error = error.err().unwrap();
        assert_eq!(error.name, "MethodNotAllowed");
        assert!(bucket.head("nothing").await.unwrap().is_none());
        service.write("a", "abc", &[]);
        let head = bucket.head("a").await.unwrap().unwrap();
        assert_eq!(size_of(&head), Some(3));
    });
}
