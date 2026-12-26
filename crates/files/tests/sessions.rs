use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use async_trait::async_trait;
use bytes::Bytes;
use cargohold::{
    BeforeChangeArgs, Body, Cms, Collection, CompletedUpload, Config, Create, Document, Error,
    Function, GenerateInstructions, Id, LocalApi, Login, Memory, Req, ReservedObject, Result,
    Segment, SegmentLimits, SegmentRequest, SegmentedUpload, SegmentedUploads, Start,
    StoredSegment, Upload, UploadHandlerArgs, UploadInstructions, UploadRequest, Value, db,
    document, handle, json, start_with, text,
};
use http::{Method, Request, StatusCode};
use tokio::sync::Notify;

const FILE: &str = "abcdefgh";
const SESSIONS: &str = "payload-upload-sessions";

#[derive(Default)]
struct Storage {
    calls: Mutex<Vec<&'static str>>,
    change: Mutex<Option<(Value, Document)>>,
    is_broken: AtomicBool,
    objects: Mutex<BTreeMap<String, Bytes>>,
    parts: Mutex<BTreeMap<u64, Bytes>>,
    steps: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap()
}

impl Storage {
    fn calls(&self) -> Vec<&'static str> {
        std::mem::take(&mut lock(&self.calls))
    }

    fn put(&self, number: u64) {
        let start = (number as usize - 1) * 3;
        let part = &FILE[start..FILE.len().min(start + 3)];
        lock(&self.parts).insert(number, part.into());
    }

    fn put_all(&self) {
        (1..=3).for_each(|number| self.put(number));
    }

    fn join(&self, key: &str) -> u64 {
        let parts = std::mem::take(&mut *lock(&self.parts));
        let object: Vec<_> = parts.into_values().flatten().collect();
        let size = object.len() as u64;
        lock(&self.objects).insert(key.into(), object.into());
        size
    }

    async fn change_session(&self, req: &Req) -> Result<()> {
        let change = lock(&self.change).take();
        if let Some((id, data)) = change {
            change_session(&req.cms, &id, data).await;
        }
        Ok(())
    }
}

async fn change_session(cms: &Cms, id: &Value, data: Document) {
    let id = Id::from_value(id).unwrap();
    let update = db::UpdateOne::new(SESSIONS, data).id(id);
    let context = db::DbContext::default();
    let changed = cms.db.update_one(&context, update).await.unwrap();
    assert!(changed.is_some());
}

#[async_trait]
impl SegmentedUploads for Storage {
    fn limits(&self) -> SegmentLimits {
        SegmentLimits {
            is_ordered: false,
            maximum_concurrency: 8,
            maximum_object_size: 1000,
            maximum_segment_count: 100,
            maximum_segment_size: 100,
            minimum_segment_size: 1,
            recommended_segment_size: Some(3),
            segment_size_granularity: 1,
        }
    }

    async fn initiate(
        &self,
        _req: &Req,
        upload: &UploadRequest,
    ) -> Result<(ReservedObject, Document)> {
        let filename = upload.filename.clone();
        let object = ReservedObject {
            object_key: "key".into(),
            storage_file_path: format!("key/{filename}"),
            filename,
            ..ReservedObject::default()
        };
        Ok((object, document! { "step": 0 }))
    }

    async fn segment_requests(
        &self,
        _upload: SegmentedUpload<'_>,
        _collection: &str,
        _mime_type: &str,
        _expires_in: u64,
        segments: &[Segment],
    ) -> Result<Vec<SegmentRequest>> {
        let segments = segments.iter();
        let requests = segments.map(|segment| SegmentRequest {
            method: "PUT".into(),
            number: segment.number,
            url: format!("https://storage.test/{}", segment.number),
            ..SegmentRequest::default()
        });
        Ok(requests.collect())
    }

    async fn stored_segments(&self, upload: SegmentedUpload<'_>) -> Result<Vec<StoredSegment>> {
        self.change_session(upload.req).await?;
        let parts = lock(&self.parts);
        let parts = parts.iter().map(|(number, data)| StoredSegment {
            number: *number,
            size: data.len() as u64,
        });
        Ok(parts.collect())
    }

    async fn complete(
        &self,
        upload: SegmentedUpload<'_>,
        _segments: &[StoredSegment],
    ) -> Result<CompletedUpload> {
        lock(&self.calls).push("complete");
        let step = upload.state["step"].as_u64().unwrap();
        if step < self.steps.load(Ordering::Relaxed) {
            return Ok(CompletedUpload::Continues(document! { "step": step + 1 }));
        }
        let size = self.join(&upload.object.storage_file_path);
        Ok(CompletedUpload::Stored { size })
    }

    async fn abort(&self, upload: SegmentedUpload<'_>) -> Result<()> {
        lock(&self.calls).push("abort");
        lock(&self.parts).clear();
        lock(&self.objects).remove(&upload.object.storage_file_path);
        Ok(())
    }

    fn reports_size(&self) -> bool {
        true
    }

    async fn stored_size(&self, upload: SegmentedUpload<'_>) -> Result<Option<u64>> {
        let objects = lock(&self.objects);
        let object = objects.get(&upload.object.storage_file_path);
        Ok(object.map(|object| object.len() as u64))
    }

    fn cleans_segments(&self) -> bool {
        true
    }

    async fn clean_segments(&self, upload: SegmentedUpload<'_>) -> Result<()> {
        lock(&self.calls).push("clean");
        self.change_session(upload.req).await?;
        match self.is_broken.load(Ordering::Relaxed) {
            true => Err(Error::internal("Storage is unavailable")),
            false => Ok(()),
        }
    }
}

#[derive(Default)]
struct Gate {
    reached: Notify,
    released: Notify,
}

struct Site {
    cms: Cms,
    gate: Arc<Gate>,
    storage: Arc<Storage>,
    token: String,
}

async fn log_in(cms: &Cms, name: &str) -> String {
    let login = document! { "email": format!("{name}@example.com"), "password": "test" };
    let create = Create::new("users", login.clone()).override_access(true);
    cms.create(create).await.unwrap();
    let login = cms.login(Login::new("users", login)).await.unwrap();
    login.token.unwrap()
}

fn media(storage: &Arc<Storage>, gate: &Arc<Gate>) -> Collection {
    let (objects, gate) = (storage.clone(), gate.clone());
    let serve = move |args: UploadHandlerArgs| {
        let object = lock(&objects.objects)
            .get(&format!("key/{}", args.filename))
            .cloned();
        async move {
            let response = object.map(|object| {
                let response = http::Response::builder();
                let response = response.header("content-length", object.len());
                response.body(Body::from(object)).unwrap()
            });
            Ok::<_, Error>(response)
        }
    };
    let generate = |_: GenerateInstructions| async { Ok::<_, Error>(Value::Null) };
    let wait = move |args: BeforeChangeArgs| {
        let gate = gate.clone();
        async move {
            if args.data["title"] == "Slow" {
                gate.reached.notify_one();
                gate.released.notified().await;
            }
            Ok::<_, Error>(None::<Document>)
        }
    };
    let upload = Upload::new()
        .disable_local_storage(true)
        .handlers([Function::new(serve)])
        .upload_instructions(UploadInstructions {
            generate: Function::new(generate),
            requires_receipt: true,
            segments: Some(storage.clone()),
            use_in_admin: true,
        });
    Collection::new("media")
        .before_change(wait)
        .field(text("title").required())
        .field(text("_objectKey"))
        .upload(upload)
}

impl Site {
    async fn new() -> Self {
        let (storage, gate) = (Arc::<Storage>::default(), Arc::<Gate>::default());
        let config = Config::new("secret", Memory)
            .collection(media(&storage, &gate))
            .collection(Collection::new("local").upload(Upload::new().disable_local_storage(true)))
            .collection(Collection::new("users").auth(true));
        let cms = start_with(config, Start::Command).await.unwrap();
        let token = log_in(&cms, "dev").await;
        Self {
            cms,
            gate,
            storage,
            token,
        }
    }

    async fn ask(&self, method: Method, path: &str, body: impl Into<Body>) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/{SESSIONS}{path}"))
            .header("authorization", format!("JWT {}", self.token))
            .header("content-type", "application/json");
        self.send(request.body(body.into()).unwrap()).await
    }

    async fn send(&self, request: Request<Body>) -> (StatusCode, Value) {
        let (head, body) = handle(&self.cms, request).await.into_parts();
        let body = body.collect(usize::MAX).await.unwrap();
        (head.status, serde_json::from_slice(&body).unwrap())
    }

    async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.ask(Method::POST, path, Bytes::from(body.to_string()))
            .await
    }

    async fn start(&self) -> Value {
        let (status, session) = self.post("", request(json!({}))).await;
        assert_eq!(status, StatusCode::CREATED, "{session}");
        session["id"].clone()
    }

    async fn sweep(&self) {
        let (status, body) = self.ask(Method::GET, "", Body::Empty).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn finish(&self, id: &Value) -> Value {
        let path = path(id, "/complete");
        let (status, body) = self.post(&path, json!({ "data": { "title": "A" } })).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    async fn stored_session(&self, id: &Value) -> Document {
        let filter = cargohold::field("id").equals(id.clone());
        let find = db::FindOne::new(SESSIONS).filter(filter);
        let found = self.cms.db.find_one(&db::DbContext::default(), find).await;
        found.unwrap().unwrap()
    }

    async fn clean_late(&self, id: &Value) -> Vec<&'static str> {
        let past = document! { "stagingCleanupDueAt": "2020-01-01T00:00:00.000Z" };
        change_session(&self.cms, id, past).await;
        self.sweep().await;
        self.storage.calls()
    }

    async fn save(&self, file: &Value, title: &str) -> (StatusCode, Value) {
        let data = json!({ "title": title });
        let body = format!(
            "--b\r\ncontent-disposition: form-data; name=\"_payload\"\r\n\r\n{data}\r\n\
             --b\r\ncontent-disposition: form-data; name=\"file\"\r\n\r\n{file}\r\n--b--\r\n"
        );
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/media")
            .header("authorization", format!("JWT {}", self.token))
            .header("content-type", "multipart/form-data; boundary=b");
        self.send(request.body(Bytes::from(body).into()).unwrap())
            .await
    }
}

fn request(changes: Value) -> Value {
    let mut request = json!({
        "collectionSlug": "media",
        "file": { "filename": "a.txt", "mimeType": "text/plain", "size": FILE.len() },
        "operation": "create",
    });
    for (name, value) in changes.as_object().unwrap() {
        request[name] = value.clone();
    }
    request
}

fn path(id: &Value, rest: &str) -> String {
    format!("/{id}{rest}")
}

fn message(body: &Value) -> &str {
    body["errors"][0]["message"].as_str().unwrap_or_default()
}

#[tokio::test]
async fn a_file_is_uploaded_in_segments() {
    let site = Site::new().await;
    let (status, session) = site.post("", request(json!({}))).await;
    assert_eq!(status, StatusCode::CREATED);
    let id = &session["id"];
    assert_eq!(session["status"], "pending");
    assert_eq!(session["completedSegments"], json!([]));
    assert_eq!(
        session["transfer"],
        json!({
            "concurrency": 4,
            "segments": [
                { "end": 3, "number": 1, "start": 0 },
                { "end": 6, "number": 2, "start": 3 },
                { "end": 8, "number": 3, "start": 6 },
            ],
        })
    );
    let missing = json!({ "data": { "title": "A" } });
    let (status, body) = site.post(&path(id, "/complete"), missing).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let text = "Upload is incomplete: 3 of 3 segments are missing.";
    assert_eq!(message(&body), text);

    site.storage.put(2);
    let instructions = path(id, "/instructions");
    let (status, body) = site.post(&instructions, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["session"]["completedSegments"], json!([2]));
    assert_eq!(body["session"]["status"], "active");
    let numbers: Vec<_> = body["requests"].as_array().unwrap().iter().collect();
    assert_eq!(numbers.len(), 2);
    assert_eq!(numbers[1]["url"], "https://storage.test/3");

    site.storage.put_all();
    let intent = json!({ "data": { "title": "Kept" }, "options": { "locale": "en" } });
    let (_, body) = site.post(&path(id, "/intent"), intent).await;
    assert_eq!(body["hasIntent"], true);
    let complete = path(id, "/complete");
    let (status, body) = site.ask(Method::POST, &complete, Body::Empty).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["doc"]["title"], "Kept");
    assert_eq!(body["doc"]["filesize"], 8);
    let session = &body["session"];
    assert_eq!(session["status"], "completed");
    assert_eq!(session["documentID"], body["doc"]["id"].to_string());
    assert_eq!(session["hasIntent"], false);

    let (_, again) = site.post(&complete, json!({})).await;
    assert_eq!(again["doc"]["id"], body["doc"]["id"]);
    let (status, body) = site.ask(Method::DELETE, &path(id, ""), Body::Empty).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(message(&body), "A completed upload cannot be cancelled.");
}

#[tokio::test]
async fn storage_may_need_several_calls() {
    let site = Site::new().await;
    site.storage.steps.store(2, Ordering::Relaxed);
    let id = site.start().await;
    site.storage.put_all();
    let (status, body) = site.post(&path(&id, "/storage"), json!({})).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(body["committing"], true);
    assert_eq!(body["session"]["isStorageComplete"], false);
    let data = json!({ "data": { "title": "A" } });
    let (status, body) = site.post(&path(&id, "/complete"), data).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(body["session"]["id"], id);
    let session = site.stored_session(&id).await;
    assert_eq!(session["status"], "pending");
    assert_eq!(session["finalizingUntil"], Value::Null);
    assert_eq!(site.finish(&id).await["doc"]["title"], "A");
    assert_eq!(site.storage.calls(), ["complete"; 3]);
}

#[tokio::test]
async fn a_stored_file_is_not_completed_again() {
    let site = Site::new().await;
    let id = site.start().await;
    site.storage.put_all();
    site.storage.join("key/a.txt");
    let (_, body) = site.post(&path(&id, "/instructions"), json!({})).await;
    assert_eq!(body["requests"], json!([]));
    assert_eq!(body["session"]["completedSegments"], json!([1, 2, 3]));
    site.storage.is_broken.store(true, Ordering::Relaxed);
    assert_eq!(site.finish(&id).await["doc"]["filesize"], 8);
    assert_eq!(site.storage.calls(), ["clean"]);
}

#[tokio::test]
async fn segments_that_arrive_late_are_removed() {
    let site = Site::new().await;
    let id = site.start().await;
    site.storage.put_all();
    site.finish(&id).await;
    let due = async || site.stored_session(&id).await["stagingCleanupDueAt"].clone();
    let is_later = |time: &Value| time.as_str() > Some("2026");
    assert!(is_later(&due().await));
    site.sweep().await;
    assert_eq!(site.storage.calls(), ["complete"]);

    site.storage.is_broken.store(true, Ordering::Relaxed);
    for _ in 1..5 {
        assert_eq!(site.clean_late(&id).await, ["clean"]);
        assert!(is_later(&due().await));
    }
    assert_eq!(site.clean_late(&id).await, ["clean"]);
    assert_eq!(due().await, Value::Null);

    site.storage.is_broken.store(false, Ordering::Relaxed);
    let cancelled = site.start().await;
    let (_, body) = site
        .ask(Method::DELETE, &path(&cancelled, ""), Body::Empty)
        .await;
    assert_eq!(body["status"], "cancelled");
    assert_eq!(site.storage.calls(), ["abort"]);
    assert_eq!(site.clean_late(&cancelled).await, ["clean"]);
    let session = site.stored_session(&cancelled).await;
    assert_eq!(session["stagingCleanupDueAt"], Value::Null);
    site.sweep().await;
    assert_eq!(site.storage.calls(), Vec::<&str>::new());
}

#[tokio::test]
async fn two_sweeps_do_not_clean_the_same_session() {
    let site = Site::new().await;
    let mut ids = Vec::new();
    for second in 1..3 {
        let id = site.start().await;
        site.storage.put_all();
        site.finish(&id).await;
        let due = format!("2020-01-01T00:00:0{second}.000Z");
        let due = document! { "stagingCleanupDueAt": due };
        change_session(&site.cms, &id, due).await;
        ids.push(id);
    }
    site.storage.calls();
    let attempted = document! { "stagingCleanupAttempts": 3 };
    *lock(&site.storage.change) = Some((ids[1].clone(), attempted));
    site.sweep().await;
    assert_eq!(site.storage.calls(), ["clean"]);
    let session = site.stored_session(&ids[1]).await;
    assert_eq!(session["stagingCleanupAttempts"], 3);
}

#[tokio::test]
async fn a_session_that_was_cancelled_meanwhile_stays_cancelled() {
    let site = Site::new().await;
    let id = site.start().await;
    let cancelled = document! { "status": "cancelled" };
    *lock(&site.storage.change) = Some((id.clone(), cancelled));
    let (status, body) = site.post(&path(&id, "/instructions"), json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(message(&body), "This upload is no longer active.");
    assert_eq!(site.stored_session(&id).await["status"], "cancelled");
}

#[tokio::test]
async fn a_running_save_keeps_its_file() {
    let site = Site::new().await;
    let id = site.start().await;
    site.storage.put_all();
    let (status, body) = site.post(&path(&id, "/storage"), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let file = &body["file"];
    site.ask(Method::DELETE, &path(&id, ""), Body::Empty).await;
    let expired = document! { "fileReferencesValidUntil": "2020-01-01T00:00:00.000Z" };
    change_session(&site.cms, &id, expired.clone()).await;
    let sweep = async {
        site.gate.reached.notified().await;
        site.sweep().await;
        assert_eq!(site.storage.calls(), ["complete"]);
        site.gate.released.notify_one();
    };
    let ((status, body), ()) = tokio::join!(site.save(file, "Slow"), sweep);
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(site.stored_session(&id).await["status"], "cancelled");

    let id = site.start().await;
    site.storage.put_all();
    let (_, body) = site.post(&path(&id, "/storage"), json!({})).await;
    site.ask(Method::DELETE, &path(&id, ""), Body::Empty).await;
    change_session(&site.cms, &id, expired).await;
    change_session(
        &site.cms,
        &id,
        document! { "cleanupCompletedAt": "2020-01-01" },
    )
    .await;
    let (status, body) = site.save(&body["file"], "Late").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(message(&body), "Invalid upload reference.");
}

#[tokio::test]
async fn requests_that_do_not_fit_are_refused() {
    let site = Site::new().await;
    let shape = "Invalid upload session request.";
    let file = |name: &str, mime_type: &str, size: Value| json!({ "file": { "filename": name, "mimeType": mime_type, "size": size } });
    let svg = "SVG and XML files must be uploaded through Payload.";
    for (changes, status, text) in [
        (json!({ "operation": "delete" }), 400, shape),
        (json!({ "docPrefix": null }), 400, shape),
        (json!({ "file": ["a.txt", 1, "text/plain", 8] }), 400, shape),
        (file("a.txt", "text/plain", json!(0)), 400, shape),
        (file("a.txt", "text/plain", json!(1.5)), 400, shape),
        (file("a.svg", "image/svg+xml", json!(8)), 400, svg),
        (
            file("a.txt", "text/plain", json!(1001)),
            400,
            "File is larger than the storage provider allows.",
        ),
        (
            json!({ "collectionSlug": "local" }),
            400,
            "Collection local does not support upload sessions.",
        ),
        (
            json!({ "operation": "update" }),
            400,
            "Replacing a file requires a target document ID.",
        ),
        (
            json!({ "operation": "update", "targetID": "missing" }),
            403,
            "You are not allowed to perform this action.",
        ),
    ] {
        let (found, body) = site.post("", request(changes.clone())).await;
        assert_eq!(found.as_u16(), status, "{changes}");
        assert_eq!(message(&body), text, "{changes}");
    }

    let id = site.start().await;
    let long = "a".repeat(256 * 1024);
    let intent = json!({ "data": { "title": long } });
    let (status, _) = site.post(&path(&id, "/intent"), intent).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let (status, body) = site.post(&path(&id, "/complete"), json!([])).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(message(&body), "Invalid upload session completion request.");
    let (status, body) = site.post(&path(&id, "/complete"), json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let text = "Document data is required to finish this upload.";
    assert_eq!(message(&body), text);

    for _ in 1..10 {
        site.start().await;
    }
    let (status, _) = site.post("", request(json!({}))).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);

    let other = Site {
        token: log_in(&site.cms, "other").await,
        cms: site.cms.clone(),
        gate: site.gate.clone(),
        storage: site.storage.clone(),
    };
    let (status, _) = other.ask(Method::GET, &path(&id, ""), Body::Empty).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, body) = other.ask(Method::GET, "", Body::Empty).await;
    assert_eq!(body["docs"], json!([]));
}
