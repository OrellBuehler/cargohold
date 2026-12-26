use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use base64::{Engine, prelude::BASE64_STANDARD};
use bytes::Bytes;
use cargohold::{
    Access, AccessArgs, Cms, Collection, Config, Memory, Start, Upload, Value, checkbox, document,
    field, json, start_with,
};
use cargohold_contracts::{
    CompletedUpload, Document, FileContent, Req, ReservedObject, SegmentedUpload, SegmentedUploads,
    UploadHandlerArgs,
    db::{self, DbContext},
};
use cargohold_files::{Client, CloudCollection, CloudFolder, serve_object};
use http::{
    HeaderMap, Method, StatusCode,
    header::{CONTENT_DISPOSITION, ETAG, IF_NONE_MATCH},
};
use percent_encoding::percent_decode_str;

use super::{
    VercelBlobStorage,
    adapter::VercelBlobAdapter,
    segments::VercelBlobSegments,
    store::{Put, Store},
    token::{Permission, client_token, store_of},
};
use crate::{
    ClientUpload, ClientUploads,
    service::{Asked, Reply, Requests, Site, reply, serve},
    staging::{part_path, parts_folder},
};

const TOKEN: &str = "vercel_blob_rw_Store1_secret";

#[derive(Clone)]
struct Object {
    data: Bytes,
    kind: String,
    max_age: String,
}

#[derive(Default)]
struct State {
    address: String,
    loses_copies: bool,
    loses_uploads: bool,
    objects: BTreeMap<String, Object>,
    parts: BTreeMap<u64, Bytes>,
}

#[derive(Clone, Default)]
struct Service(Arc<Mutex<State>>);

fn refuse(status: u16, code: &str) -> Reply {
    let error = json!({ "error": { "code": code, "message": "Refused" } });
    reply(status, &[], error.to_string())
}

fn answer(value: Value) -> Reply {
    reply(200, &[], value.to_string())
}

impl State {
    fn place(&self, url: &str) -> String {
        let path = url.strip_prefix(&format!("{}/", self.address));
        let path = path.unwrap_or(url);
        percent_decode_str(path).decode_utf8().unwrap().into()
    }

    fn describe(&self, asked: &Asked) -> Reply {
        let key = self.place(&asked.query["url"]);
        match self.objects.get(&key) {
            Some(object) => answer(json!({
                "cacheControl": format!("public, max-age={}", object.max_age),
                "contentDisposition": format!("inline; filename=\"{key}\""),
                "contentType": object.kind,
                "etag": "\"1\"",
                "pathname": key,
                "size": object.data.len(),
                "uploadedAt": "2026-01-02T03:04:05.6Z",
                "url": format!("{}/{}", self.address, key.replace(' ', "%20")),
            })),
            None => refuse(404, "not_found"),
        }
    }

    fn list(&self, folder: &str) -> Reply {
        let found = self
            .objects
            .iter()
            .filter(|(key, _)| key.starts_with(folder));
        let blobs = found.map(|(key, object)| {
            let url = format!("{}/{key}", self.address);
            json!({ "pathname": key, "size": object.data.len(), "url": url })
        });
        answer(json!({ "blobs": blobs.collect::<Vec<_>>(), "hasMore": false }))
    }

    fn put(&mut self, asked: &Asked, data: Bytes) -> Reply {
        let key = asked.query["pathname"].clone();
        if self.objects.contains_key(&key) && asked.header("x-allow-overwrite") != Some("1") {
            return refuse(400, "bad_request");
        }
        let object = Object {
            data,
            kind: asked.header("x-content-type").unwrap().into(),
            max_age: asked.header("x-cache-control-max-age").unwrap().into(),
        };
        self.objects.insert(key.clone(), object);
        answer(json!({ "etag": "\"1\"", "pathname": key }))
    }

    fn put_part(&mut self, asked: &Asked) -> Reply {
        let action = asked.header("x-mpu-action").unwrap();
        if action == "create" {
            return answer(json!({ "key": "key/ü", "uploadId": "upload" }));
        }
        if std::mem::take(&mut self.loses_uploads) {
            return refuse(404, "not_found");
        }
        assert_eq!(asked.header("x-mpu-key"), Some("key%2F%C3%BC"));
        assert_eq!(asked.header("x-mpu-upload-id"), Some("upload"));
        if action == "upload" {
            let number = asked.header("x-mpu-part-number").unwrap();
            self.parts
                .insert(number.parse().unwrap(), asked.body.clone());
            return answer(json!({ "etag": format!("part {number}") }));
        }
        let parts: Value = serde_json::from_slice(&asked.body).unwrap();
        let parts = parts.as_array().unwrap();
        let mut data = Vec::new();
        for part in parts {
            let number = part["partNumber"].as_u64().unwrap();
            assert_eq!(part["etag"], format!("part {number}"));
            data.extend_from_slice(&self.parts[&number]);
        }
        self.put(asked, data.into())
    }

    fn answer(&mut self, asked: Asked) -> Reply {
        if asked.path.starts_with("/api") {
            assert_eq!(
                asked.header("authorization"),
                Some(format!("Bearer {TOKEN}").as_str())
            );
        }
        match (&asked.method, asked.path.as_str()) {
            (&Method::GET, "/api") => match asked.query.get("prefix") {
                Some(folder) => self.list(folder),
                None => self.describe(&asked),
            },
            (&Method::PUT, "/api/") => {
                let data = match asked.query.get("fromUrl") {
                    Some(_) if self.loses_copies => Bytes::new(),
                    Some(from) => self.objects[from].data.clone(),
                    None => asked.body.clone(),
                };
                self.put(&asked, data)
            }
            (&Method::POST, "/api/mpu") => self.put_part(&asked),
            (&Method::POST, "/api/delete") => {
                let places: Value = serde_json::from_slice(&asked.body).unwrap();
                for place in places["urls"].as_array().unwrap() {
                    self.objects.remove(&self.place(place.as_str().unwrap()));
                }
                answer(Value::Null)
            }
            (_, path) => {
                let object = self.objects.get(&self.place(&path[1..]));
                object.map_or_else(
                    || reply(404, &[], ""),
                    |object| reply(200, &[], object.data.clone()),
                )
            }
        }
    }
}

impl Service {
    async fn start(&self) -> (Store, Requests) {
        let service = self.clone();
        let (address, requests) = serve(move |asked| service.0.lock().unwrap().answer(asked)).await;
        self.0.lock().unwrap().address = address.clone();
        let store = Store {
            api_url: format!("{address}/api"),
            base_url: address,
            client: Arc::new(Client::default()),
            max_age: 60,
            token: TOKEN.into(),
        };
        (store, requests)
    }

    fn read(&self, key: &str) -> Option<Bytes> {
        let state = self.0.lock().unwrap();
        state.objects.get(key).map(|object| object.data.clone())
    }

    fn keys(&self) -> Vec<String> {
        self.0.lock().unwrap().objects.keys().cloned().collect()
    }
}

async fn put(store: &Store, key: &str, data: impl Into<Bytes>) {
    let put = Put {
        allow_overwrite: true,
        content_type: "text/plain",
        max_age: 5,
        pathname: key,
    };
    let content = FileContent::Bytes(data.into());
    assert_eq!(store.put(&put, content).await.unwrap().pathname, key);
}

#[tokio::test]
async fn files_are_stored_at_once_or_in_parts() {
    let service = Service::default();
    let (store, requests) = service.start().await;
    put(&store, "a/b c.txt", "small").await;
    assert_eq!(service.read("a/b c.txt").unwrap(), "small");
    assert_eq!(requests.take().len(), 1);

    let large: Bytes = (0..52 * 1024 * 1024).map(|byte| byte as u8).collect();
    put(&store, "large", large.clone()).await;
    assert!(service.read("large").unwrap() == large);
    assert_eq!(requests.take().len(), 6);

    let place = store.url_of("a/b c.txt");
    assert!(place.ends_with("/a/b%20c.txt"));
    store.delete(&place, None).await.unwrap();
    store.delete(&place, None).await.unwrap();
    assert_eq!(service.keys(), ["large"]);
}

#[tokio::test]
async fn a_file_with_umlauts_in_its_name_and_folder_is_served() {
    let service = Service::default();
    let (store, _) = service.start().await;
    let media = Collection::new("media").upload(Upload::new());
    let site = Site::start(Config::new("secret", Memory).collection(media)).await;
    for (key, name) in [
        ("ü/ö.txt", &b"\xfc/\xf6"[..]),
        ("日/本.txt", "日/本".as_bytes()),
    ] {
        put(&store, key, "text").await;
        let mut args = UploadHandlerArgs {
            collection: "media".into(),
            doc: None,
            filename: key.into(),
            is_original: false,
            prefix: None,
            req: site.cms.request(Default::default()),
            transform: false,
            upload_reference: None,
        };
        let response = serve_object(&store, key, &args).await;
        assert_eq!(response.status(), StatusCode::OK);
        let headers = response.headers();
        let shown = [b"inline; filename=\"", name, b".txt\""].concat();
        assert_eq!(headers[CONTENT_DISPOSITION].as_bytes(), shown);

        let known = HeaderMap::from_iter([(IF_NONE_MATCH, headers[ETAG].clone())]);
        args.req = args.req.with(|parts| parts.headers = known.into());
        let response = serve_object(&store, key, &args).await;
        assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
    }
}

#[tokio::test]
async fn a_copy_keeps_its_source_and_overwrites_nothing() {
    let service = Service::default();
    let (store, _) = service.start().await;
    put(&store, "source", "source").await;
    store.copy_file("source", "folder/copy").await.unwrap();
    assert_eq!(service.read("folder/copy").unwrap(), "source");
    let max_age = service.0.lock().unwrap().objects["folder/copy"]
        .max_age
        .clone();
    assert_eq!(max_age, "5");

    put(&store, "taken", "other").await;
    let error = store.copy_file("source", "taken").await.unwrap_err();
    assert_eq!(error.status, StatusCode::CONFLICT);
    assert_eq!(service.read("taken").unwrap(), "other");
    assert!(store.copy_file("source", "source").await.is_err());
    assert!(store.copy_file("missing", "new").await.is_err());
    assert_eq!(service.keys(), ["folder/copy", "source", "taken"]);

    service.0.lock().unwrap().loses_copies = true;
    store.copy_file("source", "sent again").await.unwrap();
    assert_eq!(service.read("sent again").unwrap(), "source");
}

fn upload<'a>(
    req: &'a Req,
    object: &'a ReservedObject,
    state: &'a Document,
) -> SegmentedUpload<'a> {
    SegmentedUpload { req, object, state }
}

#[tokio::test]
async fn a_file_in_segments_is_put_together_in_steps() {
    let service = Service::default();
    let (store, _) = service.start().await;
    let object = ReservedObject {
        storage_file_path: "media/a.mp4".into(),
        ..Default::default()
    };
    for (number, data) in [(1, "one, "), (2, "two, "), (3, "three")] {
        put(&store, &part_path(&object, number).unwrap(), data).await;
    }
    put(&store, "media/b.mp4", "other").await;
    let segments = VercelBlobSegments {
        adapter: VercelBlobAdapter {
            client_uploads: true.into(),
            sources: [].into(),
            store: Arc::new(store),
        },
        folder: CloudFolder::new("media", false),
        step: Duration::ZERO,
    };
    let site = Site::start(Config::new("secret", Memory)).await;
    let req = site.cms.request(Default::default());
    let mut state = document! { "contentType": "video/mp4" };
    let stored = segments
        .stored_segments(upload(&req, &object, &state))
        .await
        .unwrap();
    let mut steps = 0;
    let size = loop {
        steps += 1;
        service.0.lock().unwrap().loses_uploads = steps == 2;
        match segments
            .complete(upload(&req, &object, &state), &stored)
            .await
            .unwrap()
        {
            CompletedUpload::Continues(next) => state = next,
            CompletedUpload::Stored { size } => break size,
        }
        assert!(service.read("media/a.mp4").is_none());
    };
    assert_eq!((size, steps), (15, 5));
    assert_eq!(service.read("media/a.mp4").unwrap(), "one, two, three");
    assert_eq!(service.keys(), ["media/a.mp4", "media/b.mp4"]);

    put(&segments.adapter.store, &parts_folder(&object), "late").await;
    segments.abort(upload(&req, &object, &state)).await.unwrap();
    assert_eq!(service.keys(), ["media/b.mp4"]);
}

#[test]
fn a_token_for_the_browser_names_one_file() {
    assert_eq!(store_of(TOKEN).as_deref(), Some("store1"));
    for wrong in [
        "",
        "vercel_blob_rw_a",
        "vercel_blob_rw_a_",
        "other_blob_rw_a_b",
    ] {
        assert_eq!(store_of(wrong), None, "{wrong}");
    }
    let permission = Permission {
        allow_overwrite: false,
        max_age: 60,
        mime_type: "image/png",
        pathname: "a/b.png",
        size: 7,
        valid_until: 30_000,
    };
    let token = client_token(TOKEN, &permission);
    let signed = token.strip_prefix("vercel_blob_client_Store1_").unwrap();
    let signed = String::from_utf8(BASE64_STANDARD.decode(signed).unwrap()).unwrap();
    let (signature, payload) = signed.split_once('.').unwrap();
    assert_eq!(signature.len(), 64);
    let payload: Value = serde_json::from_slice(&BASE64_STANDARD.decode(payload).unwrap()).unwrap();
    assert_eq!(
        payload,
        json!({
            "addRandomSuffix": false,
            "allowedContentTypes": ["image/png"],
            "cacheControlMaxAge": 60,
            "maximumSizeInBytes": 7,
            "pathname": "a/b.png",
            "validUntil": 30000,
        })
    );
}

#[tokio::test]
async fn a_token_without_the_name_of_a_store_stops_the_start() {
    let config = |storage: VercelBlobStorage| {
        let media = Collection::new("media").upload(Upload::new());
        let config = Config::new("secret", Memory).collection(media);
        start_with(
            config.storage([storage.collection("media", true)]),
            Start::Command,
        )
    };
    let wrong = || VercelBlobStorage::new("token".to_owned());
    let error = config(wrong()).await.unwrap_err();
    assert!(
        error.message.contains("vercel_blob_rw_<store_id>"),
        "{error:?}"
    );
    for off in [wrong().enabled(false), VercelBlobStorage::new(None)] {
        let cms = config(off).await.unwrap();
        let media = cms.collection("media").unwrap();
        assert!(media.upload.get().unwrap().adapter.is_none());
        assert!(
            media
                .flattened_fields
                .iter()
                .any(|field| field.name.as_deref() == Some("prefix"))
        );
    }
}

async fn add_file(cms: &Cms, slug: &str, filename: &str, prefix: &str) {
    let create = db::Create::new(
        slug,
        document! {
            "filename": filename,
            "isLocked": filename.starts_with("locked"),
            "prefix": prefix,
        },
    );
    let created = cms.db.create(&DbContext::default(), create).await;
    created.unwrap();
}

#[tokio::test]
async fn only_the_owner_of_a_file_can_have_it_overwritten() {
    let storage = |token: &str| {
        VercelBlobStorage::new(token.to_owned())
            .client_uploads(ClientUploads::new().access(|_: ClientUpload| true))
    };
    let folder = |prefix: &str| CloudCollection::new().prefix(prefix);
    let same = storage(TOKEN).collection("media", folder("media"));
    let nested = storage("vercel_blob_rw_store1_other")
        .collection("nested", folder("media"))
        .use_composite_prefixes(true);
    let elsewhere = storage("vercel_blob_rw_store2_secret").collection("elsewhere", true);
    let off = storage(TOKEN).collection("off", true).enabled(false);
    let collection = |slug: &str| {
        Collection::new(slug)
            .update_access(|_: AccessArgs| Access::Where(field("isLocked").not_equals(true)))
            .field(checkbox("isLocked"))
            .upload(Upload::new())
            .versions(false)
    };
    let config = Config::new("secret", Memory)
        .collection(collection("media"))
        .collection(collection("nested"))
        .collection(collection("elsewhere"))
        .collection(collection("off"))
        .storage([same, nested, elsewhere, off]);
    let site = Site::start(config).await;
    let cms = &site.cms;

    add_file(cms, "media", "a.png", "media").await;
    add_file(cms, "media", "locked.png", "media").await;
    add_file(cms, "media", "nested.png", "media/deep").await;
    add_file(cms, "nested", "nested.png", "deep").await;
    add_file(cms, "elsewhere", "b.png", "media").await;
    add_file(cms, "off", "b.png", "media").await;

    let (status, body) = site.ask("media", "a.png", "").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["pathname"], "media/a.png");
    assert_eq!(body["name"], "uploadToVercelBlob");
    let reference = &body["file"]["uploadReference"];
    assert!(reference.get("_objectKey").is_none() && reference["signedReceipt"].is_string());

    let (status, body) = site.ask("media", "b.png", "").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let key = &body["file"]["uploadReference"]["_objectKey"];
    let path = format!("media/{}/b.png", key.as_str().unwrap());
    assert_eq!(body["data"]["pathname"], path);

    for (slug, filename, prefix) in [
        ("nested", "a.png", ""),
        ("media", "locked.png", ""),
        ("media", "nested.png", "deep"),
        ("nested", "nested.png", "deep"),
    ] {
        let (status, _) = site.ask(slug, filename, prefix).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{slug} {filename}");
    }
}
