use std::{
    collections::BTreeMap,
    io::Cursor,
    sync::{Arc, Mutex},
};

use bytes::Bytes;
use cargohold::{
    AccessArgs, Body, ByteRange, CanTransformArgs, CloudAdapter, CloudCollection, CloudFile,
    CloudFolder, CloudStorage, CloudUpload, Cms, Collection, CollectionVersions, Config, Create,
    DeleteById, Document, DocumentExt, Error, File, FindById, GenerateInstructions, Id, ImageSize,
    LocalApi, Memory, RenameFile, Req, Response, RestoreVersion, Result, Select, SharpCollection,
    Start, TransformOperation, TransformPlan, TransformRequestArgs, TransformVariantArgs,
    TransformedRequest, TransformedVariant, UpdateById, Upload, UploadHandlerArgs,
    UploadInstructions, UploadTransformer, Validate, Value,
    db::{DbContext, Find, FindOne, UpdateOne, UpdateVersion},
    document, field, handle,
    images::{Load, Output, Sharp},
    json, register_upload_variants, relationship, sharp_transformer, start_with, text,
};
use http::{Method, Request, StatusCode};
use pictures::{corners, turned};

mod pictures;

#[derive(Default)]
struct State {
    deletes: Vec<String>,
    fails_copy: Option<StatusCode>,
    fails_upload: Option<usize>,
    files: BTreeMap<String, Bytes>,
    ranges: Vec<Option<String>>,
    uploads: usize,
}

#[derive(Clone, Default)]
struct Cloud {
    is_public: bool,
    state: Arc<Mutex<State>>,
}

impl Cloud {
    fn keys(&self) -> Vec<String> {
        self.state.lock().unwrap().files.keys().cloned().collect()
    }

    fn read(&self, key: &str) -> Option<Bytes> {
        self.state.lock().unwrap().files.get(key).cloned()
    }

    fn put(&self, key: &str, data: impl Into<Bytes>) {
        let mut state = self.state.lock().unwrap();
        state.files.insert(key.into(), data.into());
    }

    fn rename(&self, from: &str, to: &str) {
        let mut state = self.state.lock().unwrap();
        let data = state.files.remove(from).unwrap();
        state.files.insert(to.into(), data);
    }

    fn uploads(&self) -> usize {
        self.state.lock().unwrap().uploads
    }

    fn deletes(&self) -> Vec<String> {
        std::mem::take(&mut self.state.lock().unwrap().deletes)
    }
}

#[async_trait::async_trait]
impl CloudAdapter for Cloud {
    fn name(&self) -> &str {
        "test-cloud"
    }

    async fn upload(&self, upload: CloudUpload) -> Result<Document> {
        let data = upload.bytes().await?;
        let mut state = self.state.lock().unwrap();
        state.uploads += 1;
        if state.fails_upload == Some(state.uploads) {
            return Err(Error::internal("Cloud test upload failed"));
        }
        state.files.insert(upload.key.clone(), data);
        Ok(document! { "storageMarker": upload.key })
    }

    async fn copy(&self, _req: &Req, from: &str, to: &str) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        if let Some(status) = state.fails_copy {
            return Err(Error::api("Cloud copy failed", status));
        }
        if state.files.contains_key(to) {
            let message = format!("Storage destination already exists: {to}");
            return Err(Error::api(message, StatusCode::CONFLICT));
        }
        let data = state.files.get(from).cloned();
        let data = data.ok_or_else(|| Error::internal("Cloud source does not exist"))?;
        state.files.insert(to.into(), data);
        Ok(())
    }

    async fn delete(&self, _req: &Req, key: &str) -> Result<()> {
        let mut state = self.state.lock().unwrap();
        state.deletes.push(key.into());
        state.files.remove(key);
        Ok(())
    }

    async fn serve(&self, folder: &CloudFolder, args: UploadHandlerArgs) -> Result<Response> {
        let key = folder.key_of(&args).await?;
        let mut response = Response::default();
        let range = args.req.headers.get("range");
        let range = range.map(|range| range.to_str().unwrap().to_owned());
        self.state.lock().unwrap().ranges.push(range.clone());
        match self.read(&key) {
            Some(mut data) => {
                if let Some(range) = range {
                    let (start, end) = range["bytes=".len()..].split_once('-').unwrap();
                    let start: usize = start.parse().unwrap();
                    let end = end.parse().unwrap_or(usize::MAX).min(data.len() - 1);
                    let range = format!("bytes {start}-{end}/{}", data.len());
                    let headers = response.headers_mut();
                    headers.insert("content-range", range.parse().unwrap());
                    *response.status_mut() = StatusCode::PARTIAL_CONTENT;
                    data = data.slice(start..=end);
                }
                let size = data.len().into();
                response.headers_mut().insert("content-length", size);
                *response.body_mut() = data.into();
            }
            None => *response.status_mut() = StatusCode::NOT_FOUND,
        }
        Ok(response)
    }

    fn url(&self, file: &CloudFile) -> Option<String> {
        let url = format!("https://files.example.test/{}", file.key);
        self.is_public.then_some(url)
    }

    fn upload_instructions(
        &self,
        collection: &Collection,
        _folder: &CloudFolder,
    ) -> Option<UploadInstructions> {
        let generate = |args: GenerateInstructions| json!({ "file": { "filename": args.upload.filename, "uploadReference": {} } });
        ["cleaned", "filmed", "referenced"]
            .contains(&&*collection.slug)
            .then(|| UploadInstructions {
                generate: cargohold::Function::new(generate),
                requires_receipt: false,
                segments: None,
                use_in_admin: false,
            })
    }
}

fn png(width: u32) -> Bytes {
    let image = image::RgbImage::from_fn(width, width, |x, y| {
        image::Rgb([(x * 7) as u8, (y * 5) as u8, (x * y) as u8])
    });
    let mut data = Cursor::new(Vec::new());
    image.write_to(&mut data, image::ImageFormat::Png).unwrap();
    data.into_inner().into()
}

fn file(name: &str, data: Bytes) -> File {
    File {
        name: name.into(),
        mimetype: "image/png".into(),
        size: data.len() as u64,
        data,
        ..File::default()
    }
}

struct Site {
    cloud: Cloud,
    cms: Cms,
}

fn media(slug: &str, has_versions: bool) -> Collection {
    let media = Collection::new(slug)
        .authorship(false)
        .access_all()
        .upload(true)
        .field(text("storageMarker"))
        .field(relationship("related", "single"));
    match has_versions {
        true => media.versions(CollectionVersions::new().max_per_doc(3)),
        false => media.versions(false),
    }
}

trait AccessAll {
    fn access_all(self) -> Self;
}

impl AccessAll for Collection {
    fn access_all(self) -> Self {
        let allow = |_: AccessArgs| true;
        self.create_access(allow)
            .read_access(allow)
            .update_access(allow)
            .delete_access(allow)
    }
}

impl Site {
    async fn new() -> Self {
        Self::with(|_, plugin| plugin, []).await
    }

    async fn with(
        change: impl FnOnce(&Cloud, CloudStorage) -> CloudStorage,
        collections: impl IntoIterator<Item = Collection>,
    ) -> Self {
        let sized = SharpCollection::new().variants([ImageSize::new("small").width(10)]);
        let sharp = sharp_transformer().collection("sized", sized);
        Self::with_transformer(change, collections, sharp).await
    }

    async fn with_transformer(
        change: impl FnOnce(&Cloud, CloudStorage) -> CloudStorage,
        collections: impl IntoIterator<Item = Collection>,
        transformer: impl Into<UploadTransformer>,
    ) -> Self {
        let cloud = Cloud::default();
        let options = || CloudCollection::new().adapter(cloud.clone());
        let plugin = CloudStorage::new()
            .collection("single", options())
            .collection("versioned", options())
            .collection("referenced", options());
        let mut config = Config::new("secret", Memory)
            .collection(media("single", false))
            .collection(media("versioned", true))
            .collection(media("referenced", false))
            .collection(media("sized", false))
            .collections(collections);
        config.settings.storage.push(change(&cloud, plugin).into());
        config.settings.upload.transformers.push(transformer.into());
        let cms = start_with(config, Start::Command).await.unwrap();
        Self { cloud, cms }
    }

    async fn create(&self, slug: &str, file: File) -> Result<Document> {
        let create = Create::new(slug, Document::new()).file(file);
        self.cms.create(create.override_access(true)).await
    }

    async fn update(&self, slug: &str, id: &Id, file: File) -> Result<Document> {
        let update = UpdateById::new(slug, id.clone(), Document::new()).file(file);
        self.cms.update_by_id(update.override_access(true)).await
    }

    async fn rename(&self, slug: &str, id: &Id, name: &str) -> Result<Document> {
        let mut rename = RenameFile::new(slug, id.clone(), name);
        rename.override_access = true;
        self.cms.rename_file(rename).await
    }

    async fn stored(&self, slug: &str, id: &Id) -> Document {
        let find = FindOne::new(slug).filter(field("id").equals(id.clone()));
        let found = self.cms.db.find_one(&DbContext::default(), find).await;
        found.unwrap().unwrap()
    }

    async fn change(&self, slug: &str, id: &Id, data: Document) {
        let update = UpdateOne {
            filter: field("id").equals(id.clone()),
            ..UpdateOne::new(slug, data)
        };
        let ctx = DbContext::default();
        self.cms.db.update_one(&ctx, update).await.unwrap();
    }

    async fn versions(&self, slug: &str) -> Vec<Document> {
        let config = self.cms.collection(slug).unwrap();
        if !config.versions.is_enabled() {
            return Vec::new();
        }
        let find = Find::new(slug).sort(["id"]);
        let found = self.cms.db.find_versions(&DbContext::default(), find).await;
        found.unwrap().docs
    }

    async fn send(&self, method: Method, path: &str) -> (StatusCode, Bytes) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json");
        let request = request.body(Body::from(Bytes::from_static(b"{}")));
        let response = handle(&self.cms, request.unwrap()).await;
        let (head, body) = response.into_parts();
        (head.status, body.collect(usize::MAX).await.unwrap())
    }

    async fn refer(&self, method: Method, path: &str, name: &str, mime_type: &str) -> Response {
        let file = json!({
            "filename": name,
            "mimeType": mime_type,
            "size": self.cloud.read(name).unwrap().len(),
            "uploadReference": {},
        });
        let part = "--b\r\ncontent-disposition: form-data; name=";
        let body =
            format!("{part}\"_payload\"\r\n\r\n{{}}\r\n{part}\"file\"\r\n\r\n{file}\r\n--b--\r\n");
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "multipart/form-data; boundary=b")
            .body(Body::from(Bytes::from(body)));
        handle(&self.cms, request.unwrap()).await
    }

    async fn edit(&self, slug: &str, id: &Id, percent: u32, pixels: u32) -> Value {
        let crop = [
            ("[crop][unit]", "%25".to_owned()),
            ("[crop][width]", percent.to_string()),
            ("[crop][height]", percent.to_string()),
            ("[crop][x]", "0".into()),
            ("[crop][y]", "0".into()),
            ("[widthInPixels]", pixels.to_string()),
            ("[heightInPixels]", pixels.to_string()),
        ];
        let query = crop.map(|(name, value)| format!("uploadEdits{name}={value}"));
        let path = format!("/api/{slug}/{id}?{}", query.join("&"));
        let (status, body) = self.send(Method::PATCH, &path).await;
        assert_eq!(status, StatusCode::OK, "{body:?}");
        serde_json::from_slice::<Value>(&body).unwrap()["doc"].take()
    }

    async fn settle(&self) {
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
    }
}

fn key(entry: &Value) -> String {
    let get = |name: &str| entry[name].as_str().unwrap_or_default();
    let parts = [get("prefix"), get("_objectKey"), get("filename")];
    let parts: Vec<_> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    parts.join("/")
}

fn keys(doc: &Document) -> (String, String) {
    let doc = Value::Object(doc.clone());
    (key(&doc), key(&doc["original"]))
}

#[tokio::test]
async fn an_upload_is_stored_once_in_a_folder_of_its_own() {
    let site = Site::new().await;
    let data = png(20);
    let doc = site.create("single", file("a.png", data.clone())).await;
    let id = doc.unwrap().id().unwrap();
    let stored = site.stored("single", &id).await;
    let (main, original) = keys(&stored);
    assert_eq!(main, original);
    assert_eq!(main.split('/').count(), 2);
    assert_eq!(site.cloud.keys(), [main.as_str()]);
    assert_eq!(site.cloud.read(&main).unwrap(), data);
    assert_eq!(stored.text("storageMarker"), Some(main.as_str()));
    assert_eq!(stored.text("url"), Some("/api/single/file/a.png"));
    let (status, body) = site.send(Method::GET, "/api/single/file/a.png").await;
    assert_eq!((status, body), (StatusCode::OK, data));

    let second = site.update("single", &id, file("a.png", png(30))).await;
    assert_eq!(second.unwrap().text("filename"), Some("a.png"));
    let (next, _) = keys(&site.stored("single", &id).await);
    site.settle().await;
    assert_ne!(next, main);
    assert_eq!(site.cloud.keys(), [next.as_str()]);
    assert_eq!(site.cloud.deletes(), [main]);

    let delete = DeleteById::new("single", id).override_access(true);
    site.cms.delete_by_id(delete).await.unwrap();
    site.settle().await;
    assert!(site.cloud.keys().is_empty());
}

#[tokio::test]
async fn an_answer_with_values_of_the_provider_has_ids_of_related_documents() {
    let site = Site::new().await;
    let related = site.create("single", file("a.png", png(20))).await;
    let related = related.unwrap().id().unwrap();
    let id = Value::from(related.clone());
    for slug in ["single", "versioned"] {
        let data = document! { "related": related.clone() };
        let create = Create::new(slug, data).file(file("b.png", png(20)));
        let doc = site.cms.create(create.override_access(true)).await.unwrap();
        let doc_id = doc.id().unwrap();
        let updated = site.update(slug, &doc_id, file("c.png", png(20))).await;
        for doc in [&doc, &updated.unwrap()] {
            assert_eq!(doc["related"], id);
        }
        let update = UpdateById::new(slug, doc_id, Document::new());
        let doc = site.cms.update_by_id(update.override_access(true)).await;
        assert!(doc.unwrap()["related"].is_object());
    }
}

#[tokio::test]
async fn a_failed_upload_leaves_nothing_behind() {
    let site = Site::new().await;
    site.cloud.state.lock().unwrap().fails_upload = Some(1);
    let failed = site.create("single", file("a.png", png(20))).await;
    assert_eq!(failed.unwrap_err().message, "Cloud test upload failed");
    let doc = site.create("single", file("a.png", png(20))).await.unwrap();
    let id = doc.id().unwrap();
    let before = site.stored("single", &id).await;
    site.settle().await;
    let kept = site.cloud.keys();
    site.cloud.deletes();

    site.cloud.state.lock().unwrap().fails_upload = Some(3);
    let failed = site.update("single", &id, file("b.png", png(30))).await;
    assert_eq!(failed.unwrap_err().message, "Cloud test upload failed");
    site.settle().await;
    assert_eq!(site.stored("single", &id).await, before);
    assert_eq!(site.cloud.keys(), kept);
    let deletes = site.cloud.deletes();
    assert!(
        deletes.len() == 1 && deletes[0].ends_with("/b.png"),
        "{deletes:?}"
    );
}

#[tokio::test]
async fn a_crop_keeps_the_original_and_can_be_reset() {
    let site = Site::new().await;
    let data = png(40);
    for slug in ["single", "versioned"] {
        let doc = site.create(slug, file("a.png", data.clone())).await;
        let id = doc.unwrap().id().unwrap();
        let cropped = site.edit(slug, &id, 50, 20).await;
        assert_eq!(cropped["filename"], "a.png");
        assert_eq!(cropped["original"]["filename"], "a.png");
        assert_eq!(cropped["width"], 20);
        let (main, original) = keys(&site.stored(slug, &id).await);
        assert_ne!(main, original);
        assert_eq!(site.cloud.read(&original).unwrap(), data);

        let path = format!("/api/{slug}/file/a.png");
        let (_, body) = site.send(Method::GET, &path).await;
        assert_eq!(body, site.cloud.read(&main).unwrap());
        let url = cropped["original"]["url"].as_str().unwrap();
        assert_eq!(url, format!("{path}?original=true"));
        assert_eq!(site.send(Method::GET, url).await.1, data);
        let again = site.edit(slug, &id, 50, 20).await;
        assert_eq!(again["width"], 20);

        let uploads = site.cloud.uploads();
        let reset = site.edit(slug, &id, 100, 40).await;
        assert_eq!(reset["url"], path);
        assert_eq!(site.cloud.uploads(), uploads);
        let (main, own) = keys(&site.stored(slug, &id).await);
        assert_eq!((&main, &own), (&original, &original));
        site.settle().await;
        let kept = site.cloud.keys().len();
        assert_eq!(kept, if slug == "single" { 1 } else { 3 + 1 });
    }
}

#[tokio::test]
async fn a_rename_copies_and_never_overwrites() {
    let site = Site::new().await;
    let data = png(20);
    let doc = site.create("versioned", file("a.png", data.clone())).await;
    let id = doc.unwrap().id().unwrap();
    let old = keys(&site.stored("versioned", &id).await).0;
    let folder = old.strip_suffix("/a.png").unwrap();
    let taken = format!("{folder}/taken.png");
    site.cloud.put(&taken, "another file");

    let failed = site.rename("versioned", &id, "taken.png").await;
    let failed = failed.unwrap_err();
    assert_eq!(failed.status, StatusCode::CONFLICT);
    assert_eq!(failed.message, "A file named taken.png already exists.");
    for (status, expected) in [
        (
            StatusCode::PRECONDITION_FAILED,
            "A file named b.png already exists.",
        ),
        (StatusCode::BAD_GATEWAY, "Cloud copy failed"),
    ] {
        site.cloud.state.lock().unwrap().fails_copy = Some(status);
        let failed = site.rename("versioned", &id, "b.png").await;
        assert_eq!(failed.unwrap_err().message, expected);
    }
    site.cloud.state.lock().unwrap().fails_copy = None;
    assert_eq!(site.cloud.read(&taken).unwrap(), "another file");
    assert_eq!(keys(&site.stored("versioned", &id).await).0, old);

    let renamed = site.rename("versioned", &id, "b.png").await.unwrap();
    assert_eq!(renamed.text("filename"), Some("b.png"));
    assert_eq!(renamed.text("url"), Some("/api/versioned/file/b.png"));
    let new = keys(&site.stored("versioned", &id).await);
    assert_eq!(new.0, format!("{folder}/b.png"));
    assert_eq!(new.0, new.1);
    site.settle().await;
    assert_eq!(site.cloud.read(&new.0).unwrap(), data);
    assert_eq!(site.cloud.read(&old).unwrap(), data);
}

#[tokio::test]
async fn versions_keep_their_files_until_they_are_pruned() {
    let site = Site::new().await;
    let data = png(20);
    let doc = site.create("versioned", file("a.png", data.clone())).await;
    let id = doc.unwrap().id().unwrap();
    let first = keys(&site.stored("versioned", &id).await).0;
    let update = site.update("versioned", &id, file("b.png", png(30))).await;
    update.unwrap();
    let second = keys(&site.stored("versioned", &id).await).0;
    site.settle().await;
    let mut both = vec![first.clone(), second.clone()];
    both.sort();
    assert_eq!(site.cloud.keys(), both);

    let version = site.versions("versioned").await.remove(0);
    let version_id = version.id().unwrap();
    let path = format!("/api/versioned/file/a.png?version={version_id}");
    assert_eq!(
        site.send(Method::GET, &path).await,
        (StatusCode::OK, data.clone())
    );
    let other = format!("{path}&prefix=other");
    assert_eq!(
        site.send(Method::GET, &other).await.0,
        StatusCode::NOT_FOUND
    );
    let restore = RestoreVersion::new("versioned", version_id).override_access(true);
    site.cms.restore_version(restore).await.unwrap();
    let restored = keys(&site.stored("versioned", &id).await).0;
    assert!(restored != first && !both.contains(&restored));
    assert_eq!(site.cloud.read(&restored).unwrap(), data);
    assert_eq!(site.send(Method::GET, &path).await, (StatusCode::OK, data));

    for _ in 0..3 {
        let update = UpdateById::new("versioned", id.clone(), Document::new());
        let update = update.override_access(true);
        site.cms.update_by_id(update).await.unwrap();
    }
    site.settle().await;
    assert_eq!(site.cloud.keys(), [restored]);
}

async fn legacy(site: &Site, slug: &str, url: &str) -> (Id, Bytes) {
    let data = png(20);
    let doc = site.create(slug, file("a.png", data.clone())).await;
    let id = doc.unwrap().id().unwrap();
    site.cloud.rename(&site.cloud.keys()[0], "legacy.png");
    let none = document! { "filename": null, "filesize": null, "mimeType": null, "url": null };
    let data = document! {
        "_objectKey": null, "filename": "legacy.png", "original": none, "url": url,
    };
    site.change(slug, &id, data.clone()).await;
    for mut version in site.versions(slug).await {
        let mut changed = version["version"].as_object().unwrap().clone();
        changed.extend(data.clone());
        let id = version.shift_remove("id").as_ref().and_then(Id::from_value);
        version.insert("version".into(), changed.into());
        let update = UpdateVersion {
            id,
            ..UpdateVersion::new(slug, version)
        };
        let ctx = DbContext::default();
        site.cms.db.update_version(&ctx, update).await.unwrap();
    }
    (id, png(20))
}

#[tokio::test]
async fn files_of_older_documents_are_recognised_by_their_address() {
    let site = Site::new().await;
    let (id, data) = legacy(&site, "single", "/api/single/file/legacy.png").await;
    let find = FindById::new("single", id.clone()).override_access(true);
    let doc = site.cms.find_by_id(find).await.unwrap().unwrap();
    assert_eq!(doc.at("original.filename"), Some(&"legacy.png".into()));
    assert_eq!(doc.at("original.url"), doc.get("url"));
    assert_eq!(
        site.stored("single", &id).await.at("original.filename"),
        Some(&Value::Null)
    );
    let path = "/api/single/file/legacy.png";
    assert_eq!(site.send(Method::GET, path).await.1, data);
    site.update("single", &id, file("b.png", png(30)))
        .await
        .unwrap();
    site.settle().await;
    assert_eq!(site.cloud.deletes(), ["legacy.png"]);

    let site = Site::new().await;
    let (id, _) = legacy(&site, "versioned", "/api/versioned/file/legacy.png").await;
    site.update("versioned", &id, file("b.png", png(30)))
        .await
        .unwrap();
    site.settle().await;
    let versions = site.versions("versioned").await;
    let names = versions
        .iter()
        .map(|version| version.at("version.original.filename"));
    let legacy = names.filter(|name| *name == Some(&"legacy.png".into()));
    assert_eq!((versions.len(), legacy.count()), (2, 1));
    assert!(site.cloud.read("legacy.png").is_some());
}

#[tokio::test]
async fn files_at_other_addresses_are_only_deleted_with_the_document() {
    let site = Site::new().await;
    let (id, _) = legacy(&site, "single", "https://example.test/legacy.png").await;
    let failed = site.rename("single", &id, "b.png").await.unwrap_err();
    assert!(
        failed.message.contains("no managed files"),
        "{}",
        failed.message
    );
    let delete = DeleteById::new("single", id).override_access(true);
    site.cms.delete_by_id(delete).await.unwrap();
    site.settle().await;
    assert_eq!(site.cloud.deletes(), ["legacy.png"]);
}

#[tokio::test]
async fn a_reference_without_a_receipt_names_the_file_of_the_provider() {
    let site = Site::new().await;
    for (method, name, id) in [
        (Method::POST, "a.png", None),
        (Method::PATCH, "b.png", Some(1)),
    ] {
        site.cloud.put(name, png(20));
        let id = id.map(|id| format!("/{id}")).unwrap_or_default();
        let path = format!("/api/referenced{id}");
        let response = site.refer(method, &path, name, "image/png").await;
        assert!(response.status().is_success(), "{response:?}");
        site.settle().await;
        let stored = site.stored("referenced", &Id::Number(1)).await;
        assert_eq!(stored.text("filename"), Some(name));
        assert_eq!(stored.at("original.filename").and_then(Value::as_str), None);
        assert_eq!(site.cloud.keys(), [name]);
        assert_eq!(site.cloud.read(name).unwrap(), png(20));
    }
}

#[tokio::test]
async fn only_the_needed_parts_of_a_film_are_read() {
    let part = |name: &str, size: usize| {
        let head = [&(size as u32).to_be_bytes()[..], name.as_bytes()].concat();
        [head, vec![7; size - 8]].concat()
    };
    let start = b"\0\0\0\x18ftypisom\0\0\0\0isomiso2".to_vec();
    let index = part("moov", 100);
    let film: Bytes = [start.clone(), part("mdat", 200_000), index.clone()]
        .concat()
        .into();
    let place = (film.len() - index.len()) as u64;
    let read = Arc::new(Mutex::new(Vec::new()));
    let seen = read.clone();
    let poster = UploadTransformer::new("poster")
        .mime_types(["video/mp4"])
        .init(|config: Config| {
            let sizes = [("filmed", vec![ImageSize::new("poster")])];
            register_upload_variants(config, "poster", sizes)
        })
        .transform_variant(move |args: TransformVariantArgs| {
            let seen = seen.clone();
            async move {
                let range = ByteRange {
                    start: place,
                    end: None,
                };
                let bytes = args.source.read(Some(range)).await?;
                seen.lock().unwrap().push(bytes);
                Ok::<_, Error>(TransformedVariant::from(file("poster.png", png(20))))
            }
        });
    let change = |cloud: &Cloud, plugin: CloudStorage| {
        plugin.collection("filmed", CloudCollection::new().adapter(cloud.clone()))
    };
    let site = Site::with_transformer(change, [media("filmed", false)], poster).await;
    site.cloud.put("film.mp4", film.clone());
    let response = site
        .refer(Method::POST, "/api/filmed", "film.mp4", "video/mp4")
        .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(*read.lock().unwrap(), [Bytes::from(index)]);
    let ranges = std::mem::take(&mut site.cloud.state.lock().unwrap().ranges);
    let size = |range: Option<String>| {
        let range = range.expect("the whole film is never read");
        let (start, end) = range["bytes=".len()..].split_once('-').unwrap();
        let end = end.parse().unwrap_or(film.len() - 1);
        end - start.parse::<usize>().unwrap() + 1
    };
    let total: usize = ranges.into_iter().map(size).sum();
    assert!(total < 8 * 1024, "{total}");
    let doc = site.stored("filmed", &Id::Number(1)).await;
    assert_eq!(doc.get("filesize"), Some(&film.len().into()));
    let poster = doc.at("variants.poster.filename").and_then(Value::as_str);
    let path = format!("/api/filmed/file/{}", poster.unwrap());
    assert_eq!(
        site.send(Method::GET, &path).await,
        (StatusCode::OK, png(20))
    );

    site.cloud
        .put("broken.mp4", [start, vec![0xff; 64]].concat());
    let response = site
        .refer(Method::POST, "/api/filmed", "broken.mp4", "video/mp4")
        .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(read.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_file_built_on_request_is_found_by_its_folder() {
    let crop = UploadTransformer::new("crop")
        .mime_types(["image/png"])
        .can_transform(|args: CanTransformArgs| TransformPlan {
            can_transform: args.operation == TransformOperation::Request,
            handled_transform_keys: vec!["crop".into()],
            options: None,
        })
        .handle_request(async |args: TransformRequestArgs| {
            Ok::<_, Error>(TransformedRequest {
                is_complete: true,
                response: Some(args.original_file.call(()).await?),
            })
        });
    let change = |cloud: &Cloud, plugin: CloudStorage| {
        plugin.collection("built", CloudCollection::new().adapter(cloud.clone()))
    };
    let site = Site::with_transformer(change, [media("built", false)], crop).await;
    let mut docs = Vec::new();
    let side = json!({ "x": 0, "y": 0, "width": 9, "height": 9 });
    for (prefix, width) in [("a", 20), ("b", 30)] {
        let data = document! { "prefix": prefix, "_transforms": { "crop": side } };
        let create = Create::new("built", data).file(file("a.png", png(width)));
        let doc = site.cms.create(create.override_access(true)).await.unwrap();
        assert_eq!(doc.get("_stored"), Some(&false.into()));
        docs.push((doc, width));
    }
    for (doc, width) in docs {
        assert_eq!(doc.text("filename"), Some("a.png"));
        let find = FindById::new("built", doc.id().unwrap())
            .override_access(true)
            .select(Select::include(["url"]));
        let selected = site.cms.find_by_id(find).await.unwrap().unwrap();
        assert_eq!(selected.get("url"), doc.get("url"));
        let url = doc.text("url").unwrap();
        assert_eq!(
            site.send(Method::GET, url).await,
            (StatusCode::OK, png(width))
        );
    }
}

#[tokio::test]
async fn public_files_have_the_address_of_the_provider() {
    let site = Site::with(
        |cloud, plugin| {
            let public = Cloud {
                is_public: true,
                state: cloud.state.clone(),
            };
            let options = CloudCollection::new()
                .adapter(public)
                .disable_payload_access_control(true)
                .prefix("media");
            let custom =
                CloudCollection::new()
                    .adapter(cloud.clone())
                    .file_url(|file: CloudFile| {
                        let variant = file.variant.map(|variant| variant.name);
                        let variant = variant.unwrap_or_default();
                        Some(format!(
                            "https://cdn.example.test/{variant}/{}",
                            file.filename
                        ))
                    });
            plugin
                .collection("public", options)
                .collection("sized", custom)
        },
        [media("public", false)],
    )
    .await;
    let doc = site
        .create("public", file("a b.png", png(20)))
        .await
        .unwrap();
    let key = &site.cloud.keys()[0];
    assert!(key.starts_with("media/"));
    let url = Value::from(format!("https://files.example.test/{key}"));
    assert_eq!(doc.get("url"), Some(&url));
    assert_eq!(doc.at("original.url"), Some(&url));
    let find = FindById::new("public", doc.id().unwrap())
        .override_access(true)
        .select(Select::include(["url"]));
    let selected = site.cms.find_by_id(find).await.unwrap().unwrap();
    assert_eq!(selected.get("url"), Some(&url));
    let (status, _) = site.send(Method::GET, "/api/public/file/a%20b.png").await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);

    let doc = site.create("sized", file("a.png", png(20))).await.unwrap();
    assert_eq!(doc.text("url"), Some("https://cdn.example.test//a.png"));
    let small = doc.at("variants.small.url").and_then(Value::as_str);
    assert_eq!(small, Some("https://cdn.example.test/small/a-10x10.png"));
}

#[tokio::test]
async fn an_avif_image_becomes_png_and_its_sizes_stay_avif() {
    let format = |name: &str| document! { "format": name };
    let options = SharpCollection::new()
        .format_options(format("png"))
        .variants([ImageSize::new("small").width(32)]);
    let site = Site::with_transformer(
        |_, plugin| plugin,
        [],
        sharp_transformer().collection("single", options),
    )
    .await;
    let data = Bytes::from_static(include_bytes!("two-colours.avif"));
    let upload = File {
        mimetype: "image/avif".into(),
        ..file("a.avif", data)
    };
    let doc = site.create("single", upload).await.unwrap();
    let of = |path: &str| doc.at(path).cloned().unwrap_or_default();
    assert_eq!(of("mimeType"), json!("image/png"));
    assert_eq!([of("width"), of("height")], [json!(64), json!(48)]);
    assert_eq!(of("variants.small.mimeType"), json!("image/avif"));
    assert_eq!(
        [of("variants.small.width"), of("variants.small.height")],
        [json!(32), json!(24)]
    );

    let read = async |path: &str| {
        let url = of(path);
        let (status, data) = site.send(Method::GET, url.as_str().unwrap()).await;
        assert_eq!(status, StatusCode::OK);
        data
    };
    let small = read("variants.small.url").await;
    let png = Output::from_document(&format("png")).unwrap();
    let small = Sharp::new(small, Load::default()).to_format(png);
    for (data, width) in [(read("url").await, 64), (small.encode().unwrap().data, 32)] {
        let image = image::load_from_memory(&data).unwrap().into_rgb8();
        assert_eq!(image.width(), width);
        for (x, colour) in [(2, [200, 30, 40]), (width - 3, [30, 60, 210])] {
            let pixel = image.get_pixel(x, 5).0;
            let is_close = |(a, b): (u8, u8)| a.abs_diff(b) < 12;
            assert!(pixel.into_iter().zip(colour).all(is_close), "{pixel:?}");
        }
    }
}

#[tokio::test]
async fn a_turned_photo_in_a_cloud_is_cut_in_the_right_place() {
    let site = Site::new().await;
    let photo = File {
        mimetype: "image/jpeg".into(),
        ..file("a.jpg", turned("jpg", 6))
    };
    let doc = site.create("single", photo).await.unwrap();
    let id = doc.id().unwrap();
    let mut original = doc["original"].as_object().unwrap().clone();
    assert_eq!(
        (&original["width"], &original["height"]),
        (&60.into(), &80.into())
    );
    original.extend(document! { "width": 80, "height": 60 });
    let older = document! { "width": 80, "height": 60, "original": original };
    site.change("single", &id, older).await;
    site.cloud.state.lock().unwrap().ranges.clear();

    let doc = site.edit("single", &id, 50, 30).await;
    assert_eq!(site.cloud.state.lock().unwrap().ranges.len(), 1);
    assert_eq!((&doc["width"], &doc["height"]), (&json!(30), &json!(30)));
    let original = &doc["original"];
    assert_eq!(
        (&original["width"], &original["height"]),
        (&json!(60), &json!(80))
    );
    let (_, data) = site.send(Method::GET, doc["url"].as_str().unwrap()).await;
    assert_eq!(corners(&data), ["red"; 4]);
}

#[tokio::test]
async fn files_without_metadata_go_through_the_server() {
    let collection = media("cleaned", false).upload(Upload::new().remove_metadata(true));
    let site = Site::with(
        |cloud, plugin| {
            let options = CloudCollection::new().adapter(cloud.clone());
            plugin.collection("cleaned", options)
        },
        [collection],
    );
    let site = site.await;
    let collection = site.cms.collection("cleaned").unwrap();
    let upload = collection.upload.get().unwrap();
    assert!(upload.upload_instructions.is_none());

    let photo = turned("jpg", 6);
    let secret = b"47.3769 N 8.5417 E";
    let data = Bytes::from([&photo[..], secret].concat());
    site.cloud.put("direct.jpg", data.clone());
    let refused = site.refer(Method::POST, "/api/cleaned", "direct.jpg", "image/jpeg");
    assert_eq!(refused.await.status(), StatusCode::BAD_REQUEST);
    assert_eq!(site.cloud.keys(), ["direct.jpg"]);

    let doc = site.create("cleaned", file("a.jpg", data)).await.unwrap();
    assert_eq!(site.cloud.keys().len(), 2);
    assert!(site.cloud.read(&keys(&doc).0).unwrap() == photo);
}

#[tokio::test]
async fn prefixes_are_kept_inside_the_folder_of_the_collection() {
    for (is_composite, prefix, key) in [(false, "media/b", "media/b/"), (true, "b", "media/b/")] {
        let change = |cloud: &Cloud, plugin: CloudStorage| {
            let options = CloudCollection::new()
                .adapter(cloud.clone())
                .prefix("media");
            plugin
                .collection("prefixed", options)
                .use_composite_prefixes(is_composite)
        };
        let site = Site::with(change, [media("prefixed", false)]).await;
        let data = document! { "prefix": "../b" };
        let create = Create::new("prefixed", data).file(file("a.png", png(20)));
        let doc = site.cms.create(create.override_access(true)).await.unwrap();
        assert_eq!(doc.text("prefix"), Some(prefix));
        assert!(site.cloud.keys()[0].starts_with(key));
        let url = format!(
            "/api/prefixed/file/a.png?prefix={}",
            prefix.replace('/', "%2F")
        );
        assert_eq!(doc.text("url"), Some(url.as_str()));
        assert_eq!(
            site.send(Method::GET, &url).await,
            (StatusCode::OK, png(20))
        );

        let id = doc.id().unwrap();
        let data = document! { "prefix": "c" };
        let update = UpdateById::new("prefixed", id, data).override_access(true);
        let doc = site.cms.update_by_id(update).await.unwrap();
        let moved = if is_composite { "c" } else { "media/c" };
        assert_eq!(doc.text("prefix"), Some(moved));

        let doc = site
            .create("prefixed", file("b.png", png(20)))
            .await
            .unwrap();
        let default = if is_composite { "" } else { "media" };
        assert_eq!(doc.text("prefix"), Some(default));
    }
}

#[tokio::test]
async fn an_answer_to_a_new_file_names_the_prefix_in_every_address() {
    let change = |cloud: &Cloud, plugin: CloudStorage| {
        let options = CloudCollection::new().adapter(cloud.clone());
        plugin
            .collection("prefixed", options)
            .use_composite_prefixes(true)
    };
    let options = SharpCollection::new().format_options(document! { "format": "png" });
    let sharp = sharp_transformer().collection("prefixed", options);
    let site = Site::with_transformer(change, [media("prefixed", false)], sharp).await;
    let doc = site.create("prefixed", file("a.png", png(20))).await;
    let id = doc.unwrap().id().unwrap();
    let data = document! { "prefix": "b" };
    let update = UpdateById::new("prefixed", id.clone(), data).file(file("b.png", png(20)));
    let doc = site.cms.update_by_id(update.override_access(true)).await;
    let doc = doc.unwrap();
    let original = doc.at("original.url").and_then(Value::as_str);
    assert_eq!(doc.text("url"), Some("/api/prefixed/file/b.png?prefix=b"));
    assert_eq!(
        original,
        Some("/api/prefixed/file/b.png?original=true&prefix=b")
    );

    let update = UpdateById::new("prefixed", id, Document::new()).override_access(true);
    let doc = site.cms.update_by_id(update).await.unwrap();
    let original = doc.at("original.url").and_then(Value::as_str);
    assert_eq!(original, Some("/api/prefixed/file/b.png?original=true"));
}

#[tokio::test]
async fn a_validation_ignores_the_mark_of_stored_files() {
    let site = Site::new().await;
    let data = document! { "_stored": 1.5, "original": { "_stored": "a" } };
    let validate = Validate::new("single").data(data).override_access(true);
    assert!(site.cms.validate(validate).await.unwrap().valid);
}

#[tokio::test]
async fn a_disabled_plugin_only_adds_its_fields() {
    let options = || CloudCollection::new().prefix("media");
    let config = Config::new("secret", Memory).collection(media("single", false));
    let plugin = CloudStorage::new().collection("single", options());
    let without_adapter = plugin.apply(config.clone()).unwrap();
    assert_eq!(without_adapter.collections[0].fields.len(), 2);
    let disabled = plugin.enabled(false).apply(config).unwrap();
    let names: Vec<_> = disabled.collections[0]
        .fields
        .iter()
        .filter_map(|field| field.name())
        .collect();
    assert_eq!(
        names,
        ["storageMarker", "related", "url", "prefix", "_objectKey"]
    );
    let upload = disabled.collections[0].upload.get().unwrap();
    assert!(upload.file_store.is_none());
}
