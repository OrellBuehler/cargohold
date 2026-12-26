use std::{
    collections::HashMap,
    env, fs,
    path::PathBuf,
    process,
    sync::{Arc, Mutex},
};

use bytes::Bytes;
use cargohold::{
    Body, Cms, Collection, Config, Create, Document, Error, Function, GenerateInstructions,
    LocalApi, Login, Memory, Response, Start, Upload, UploadHandlerArgs, UploadInstructions, Value,
    document, handle, json, start_with, text,
};
use cargohold_files::Receipt;
use http::{Method, Request, StatusCode};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x02\x08\x06\0\0\0";

fn video() -> Vec<u8> {
    let mut video = b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom\0\0\x13\x88mdat".to_vec();
    video.resize(5024, 0);
    video.extend(b"\0\0\0\x08free");
    video
}

#[derive(Clone, Copy, PartialEq)]
enum Ranges {
    Honored,
    Ignored,
}

#[derive(Clone)]
struct Provider {
    allows_overwrite: bool,
    calls: Arc<Mutex<Vec<String>>>,
    content_type: Option<&'static str>,
    objects: Arc<Mutex<HashMap<String, Bytes>>>,
    ranges: Ranges,
}

impl Provider {
    fn new(ranges: Ranges) -> Self {
        Self {
            allows_overwrite: false,
            calls: Arc::default(),
            content_type: None,
            objects: Arc::default(),
            ranges,
        }
    }

    fn put(&self, key: &str, data: &[u8]) {
        let mut objects = self.objects.lock().unwrap();
        objects.insert(key.into(), Bytes::copy_from_slice(data));
    }

    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut self.calls.lock().unwrap())
    }

    fn answer(&self, args: UploadHandlerArgs) -> Option<Response> {
        let reference = args.upload_reference?;
        let key = format!(
            "{}/{}",
            reference["_objectKey"].as_str().unwrap(),
            args.filename
        );
        let object = self.objects.lock().unwrap().get(&key)?.clone();
        let range = args.req.headers.get("range");
        let range = range.map(|range| range.to_str().unwrap().to_owned());
        let call = range.clone().unwrap_or_else(|| "everything".into());
        self.calls.lock().unwrap().push(call);
        let mut response = http::Response::builder();
        if let Some(content_type) = self.content_type {
            response = response.header("content-type", content_type);
        }
        let range = range.filter(|_| self.ranges == Ranges::Honored);
        let response = match range {
            None => response
                .header("content-length", object.len())
                .body(object.into()),
            Some(range) => {
                let (start, last) = range
                    .strip_prefix("bytes=")
                    .unwrap()
                    .split_once('-')
                    .unwrap();
                let start: usize = start.parse().unwrap();
                let end = object.len().min(last.parse::<usize>().unwrap() + 1);
                let range = format!("bytes {start}-{}/{}", end - 1, object.len());
                response
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header("content-range", range)
                    .body(object.slice(start..end).into())
            }
        };
        Some(response.unwrap())
    }

    fn upload(&self, upload: Upload) -> Upload {
        let provider = self.clone();
        let allow_overwrite = self.allows_overwrite;
        let generate = Function::new(
            move |GenerateInstructions { req, upload, .. }: GenerateInstructions| async move {
                let receipt = Receipt {
                    object_key: Some("key".into()),
                    adapter_data: Some(document! { "bucket": "one" }),
                    allow_overwrite,
                    collection_slug: upload.collection_slug,
                    filename: upload.filename.clone(),
                    file_prefix: String::new(),
                    storage_file_path: format!("media/key/{}", upload.filename),
                    ..Receipt::default()
                };
                Ok::<_, Error>(json!({
                    "filename": upload.filename,
                    "mimeType": upload.mime_type,
                    "size": upload.filesize,
                    "uploadReference": { "note": "mine", "signedReceipt": receipt.sign(&req)? },
                }))
            },
        );
        upload
            .disable_local_storage(true)
            .handlers([Function::new(move |args: UploadHandlerArgs| {
                let answer = provider.answer(args);
                async move { Ok::<_, Error>(answer) }
            })])
            .upload_instructions(UploadInstructions {
                generate,
                requires_receipt: true,
                segments: None,
                use_in_admin: true,
            })
    }
}

struct Site {
    cms: Cms,
    directory: PathBuf,
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

impl Site {
    async fn new(name: &str, change: impl FnOnce(Upload) -> Upload) -> Self {
        let directory = env::temp_dir().join(format!("two_steps_{name}_{}", process::id()));
        let upload = Upload::new().static_dir(directory.join("media").to_str().unwrap());
        let media = Collection::new("media").upload(change(upload));
        let other = Collection::new("other").upload(Upload::new().disable_local_storage(true));
        let users = Collection::new("users").auth(true).field(text("name"));
        let mut config = Config::new("secret", Memory)
            .collection(media)
            .collection(other)
            .collection(users);
        config.settings.upload.temp_file_dir = Some(directory.to_str().unwrap().into());
        let cms = start_with(config, Start::Command).await.unwrap();
        Self { cms, directory }
    }

    async fn token(&self, name: &str) -> String {
        let login = document! { "email": format!("{name}@example.com"), "password": "test" };
        let create = Create::new("users", login.clone()).override_access(true);
        self.cms.create(create).await.unwrap();
        let login = self.cms.login(Login::new("users", login)).await.unwrap();
        login.token.unwrap()
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        token: &str,
        content_type: &str,
        body: impl Into<Body>,
    ) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("authorization", format!("JWT {token}"))
            .header("content-type", content_type);
        let response = handle(&self.cms, request.body(body.into()).unwrap()).await;
        let (head, body) = response.into_parts();
        let body = body.collect(usize::MAX).await.unwrap();
        let body = serde_json::from_slice(&body).unwrap_or_default();
        (head.status, body)
    }

    async fn instructions(
        &self,
        token: &str,
        name: &str,
        mime_type: &str,
        size: usize,
    ) -> (StatusCode, Value) {
        let body = json!({
            "collectionSlug": "media", "filename": name, "filesize": size, "mimeType": mime_type,
        });
        let path = "/api/upload-instructions";
        let body = Bytes::from(body.to_string());
        self.send(Method::POST, path, token, "application/json", body)
            .await
    }

    async fn create(&self, token: &str, slug: &str, file: &Value) -> (StatusCode, Value) {
        let body = format!(
            "--b\r\ncontent-disposition: form-data; name=\"_payload\"\r\n\r\n{{}}\r\n\
             --b\r\ncontent-disposition: form-data; name=\"file\"\r\n\r\n{file}\r\n--b--\r\n"
        );
        let content_type = "multipart/form-data; boundary=b";
        let path = format!("/api/{slug}");
        let body = Bytes::from(body);
        self.send(Method::POST, &path, token, content_type, body)
            .await
    }

    async fn upload(&self, provider: &Provider, name: &str, mime_type: &str, data: &[u8]) -> Value {
        let token = self.token("dev").await;
        provider.put(&format!("key/{name}"), data);
        let (status, file) = self.instructions(&token, name, mime_type, data.len()).await;
        assert_eq!(status, StatusCode::OK, "{file}");
        let (status, body) = self.create(&token, "media", &file).await;
        assert_eq!(self.temp_files(), Vec::<String>::new());
        match status {
            StatusCode::CREATED => body["doc"].clone(),
            _ => json!({ "status": status.as_u16(), "message": message(&body) }),
        }
    }

    fn temp_files(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.directory).into_iter().flatten();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        names.filter(|name| name.starts_with("payload-")).collect()
    }
}

fn message(body: &Value) -> String {
    let error = &body["errors"][0];
    let detail = &error["data"]["errors"][0]["message"];
    let message = detail.as_str().or(error["message"].as_str());
    message.unwrap_or_default().into()
}

fn part(doc: &Value, names: &[&str]) -> Document {
    let doc = doc.as_object().unwrap();
    let values = names.iter().filter_map(|name| {
        let value = doc.get(*name)?.clone();
        Some(((*name).to_owned(), value))
    });
    values.collect()
}

#[tokio::test]
async fn a_staged_file_is_stored_with_its_document() {
    let site = Site::new("staged", |upload| upload).await;
    let (dev, other) = (site.token("dev").await, site.token("other").await);

    let (status, _) = site.instructions("", "a.png", "image/png", PNG.len()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = site
        .instructions(&dev, "a.exe", "application/octet-stream", 1)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        message(&body),
        "File type 'application/octet-stream' is not allowed."
    );

    let (status, body) = site
        .instructions(&dev, "a.png", "image/png", PNG.len())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["type"], "http");
    assert_eq!(body["request"]["method"], "PUT");
    let url = body["request"]["url"].as_str().unwrap();
    let put = async |data: &'static [u8]| {
        let data = Bytes::from_static(data);
        site.send(Method::PUT, url, "", "image/png", data).await
    };
    let file = &body["file"];

    let (status, body) = site.create(&dev, "media", file).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(message(&body), "Staged upload was not found.");
    let (status, body) = put(&PNG[1..]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        message(&body),
        "Uploaded file size does not match the expected size."
    );
    let (_, body) = put(&[0; 100]).await;
    assert_eq!(message(&body), "Uploaded file is larger than expected.");
    assert_eq!(put(PNG).await.0, StatusCode::NO_CONTENT);

    for (token, slug) in [(&other, "media"), (&dev, "other")] {
        let (status, _) = site.create(token, slug, file).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (status, body) = site.create(&dev, "media", file).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        part(
            &body["doc"],
            &["filename", "filesize", "height", "mimeType", "width"]
        ),
        document! {
            "filename": "a.png", "filesize": PNG.len(), "height": 2, "mimeType": "image/png", "width": 3,
        }
    );
    let folder = site.directory.join("media");
    assert_eq!(fs::read(folder.join("a.png")).unwrap(), PNG);
    let staged = fs::read_dir(folder.join(".payload-staged-uploads")).unwrap();
    assert_eq!(staged.count(), 0);
    let (_, body) = site.create(&dev, "media", file).await;
    assert_eq!(message(&body), "Staged upload was not found.");
}

#[tokio::test]
async fn a_staged_file_can_be_removed_before_its_document_is_saved() {
    let site = Site::new("removed", |upload| upload).await;
    let dev = site.token("dev").await;
    let (_, body) = site
        .instructions(&dev, "a.png", "image/png", PNG.len())
        .await;
    let url = body["request"]["url"].as_str().unwrap();
    let data = Bytes::from_static(PNG);
    site.send(Method::PUT, url, "", "image/png", data).await;
    let (status, _) = site
        .send(Method::DELETE, url, "", "image/png", Body::Empty)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = site.create(&dev, "media", &body["file"]).await;
    assert_eq!(message(&body), "Staged upload was not found.");
    let (status, _) = site
        .send(
            Method::PUT,
            &format!("{url}x"),
            "",
            "image/png",
            Body::Empty,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn only_the_start_of_an_image_is_read_from_the_provider() {
    let provider = Provider::new(Ranges::Honored);
    let site = Site::new("image", |upload| provider.upload(upload)).await;
    let doc = site.upload(&provider, "a.png", "image/png", PNG).await;
    assert_eq!(
        part(&doc, &["filename", "filesize", "height", "width"]),
        document! { "filename": "a.png", "filesize": PNG.len(), "height": 2, "width": 3 }
    );
    assert_eq!(provider.calls(), ["bytes=0-1048575"]);
}

#[tokio::test]
async fn a_video_is_checked_through_ranges() {
    let provider = Provider::new(Ranges::Honored);
    let videos = |upload: Upload| provider.upload(upload).mime_types(["video/*"]);
    let site = Site::new("video", videos).await;
    let doc = site.upload(&provider, "a.mp4", "video/mp4", &video()).await;
    assert_eq!(doc["filename"], "a.mp4");
    assert_eq!(
        provider.calls(),
        ["bytes=0-0", "bytes=0-4099", "bytes=5024-5031"]
    );

    let site = Site::new("video_broken", videos).await;
    let broken = [&video()[..], b"more"].concat();
    let doc = site.upload(&provider, "a.mp4", "video/mp4", &broken).await;
    assert_eq!(
        doc,
        json!({ "status": 400, "message": "Invalid or corrupted ISO base media file." })
    );
}

#[tokio::test]
async fn a_provider_without_ranges_sends_the_file_once() {
    let provider = Provider::new(Ranges::Ignored);
    let videos = |upload: Upload| provider.upload(upload).mime_types(["video/*"]);
    let site = Site::new("no_ranges", videos).await;
    let doc = site.upload(&provider, "a.mp4", "video/mp4", &video()).await;
    assert_eq!(doc["filename"], "a.mp4");
    assert_eq!(
        provider.calls(),
        ["bytes=0-0", "bytes=0-4099", "everything"]
    );
}

#[tokio::test]
async fn the_type_of_the_provider_wins() {
    let mut provider = Provider::new(Ranges::Honored);
    provider.content_type = Some("video/quicktime");
    let videos = |upload: Upload| provider.upload(upload).mime_types(["video/*"]);
    let site = Site::new("type", videos).await;
    let doc = site.upload(&provider, "a.mp4", "video/mp4", &video()).await;
    assert_eq!(doc["mimeType"], "video/quicktime");
    assert_eq!(
        provider.calls(),
        ["bytes=0-0", "bytes=0-4099", "everything"]
    );
}

#[tokio::test]
async fn a_file_with_another_size_is_refused() {
    let provider = Provider::new(Ranges::Honored);
    let site = Site::new("size", |upload| provider.upload(upload)).await;
    let dev = site.token("dev").await;
    provider.put("key/a.txt", b"text");
    let (_, file) = site.instructions(&dev, "a.txt", "text/plain", 5).await;
    let (status, body) = site.create(&dev, "media", &file).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        message(&body),
        "Uploaded source size does not match the declared size."
    );
}

#[tokio::test]
async fn a_receipt_is_only_good_for_its_own_upload() {
    let provider = Provider::new(Ranges::Honored);
    let site = Site::new("receipt", |upload| provider.upload(upload)).await;
    let (dev, other) = (site.token("dev").await, site.token("other").await);
    provider.put("key/a.txt", b"text");
    provider.put("key/b.txt", b"text");
    let (_, file) = site.instructions(&dev, "a.txt", "text/plain", 4).await;

    let refused = async |token: &str, file: &Value| {
        let (status, body) = site.create(token, "media", file).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(message(&body), "Invalid upload reference.", "{file}");
    };
    refused(&other, &file).await;
    for (path, value) in [
        ("/filename", json!("b.txt")),
        ("/size", json!(-1)),
        ("/size", json!("4")),
        ("/uploadReference", json!({})),
        ("/uploadReference", json!("text")),
        ("/uploadReference/signedReceipt", json!("a.b")),
        ("/uploadReference/note", json!("")),
    ] {
        let mut changed = file.clone();
        *changed.pointer_mut(path).unwrap() = value.clone();
        if path.ends_with("note") {
            changed["uploadReference"]["prefix"] = json!("elsewhere");
        }
        refused(&dev, &changed).await;
    }
    let (status, _) = site.create(&dev, "media", &file).await;
    assert_eq!(status, StatusCode::CREATED);
    refused(&dev, &file).await;
}
