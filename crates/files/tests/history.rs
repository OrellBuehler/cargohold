use std::{
    collections::BTreeMap,
    env, fmt, fs,
    path::{Path, PathBuf},
    process,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use bytes::Bytes;
use cargohold::{
    Access, AccessArgs, AfterChangeArgs, AfterDeleteArgs, AfterOperationArgs, BeforeChangeArgs,
    BeforeDeleteArgs, Body, CanTransformArgs, Cms, Collection, CollectionVersions, Config, Create,
    Delete, DeleteById, Document, DocumentExt, Duplicate, Error, File, HookOperation, Id,
    ImageSize, LocalApi, Localization, Memory, RenameFile, Response, RestoreVersion, Result,
    SanitizedConfig, Start, TransformFileArgs, TransformOperation, TransformPlan, TransformPurpose,
    TransformRequestArgs, TransformVariantArgs, TransformedFile, TransformedRequest,
    TransformedVariant, UpdateById, Upload, UploadTransformer, Value, db,
    db::{
        CreateVersion, Database, DatabaseAdapter, DbContext, Find, FindOne, IdType, UpdateVersion,
    },
    document, field, handle, json, register_upload_variants, start_with, text,
};
use http::{Method, Request, StatusCode, header::LOCATION};

#[derive(Clone, Default)]
struct Kept(Arc<Mutex<Option<Arc<dyn Database>>>>);

impl fmt::Debug for Kept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Kept")
    }
}

#[async_trait::async_trait]
impl DatabaseAdapter for Kept {
    fn name(&self) -> &str {
        Memory.name()
    }

    fn default_id_type(&self) -> IdType {
        Memory.default_id_type()
    }

    fn allow_id_on_create(&self) -> bool {
        Memory.allow_id_on_create()
    }

    async fn connect(&self, config: Arc<SanitizedConfig>) -> Result<Arc<dyn Database>> {
        let new = Memory.connect(config).await?;
        Ok(self.0.lock().unwrap().get_or_insert(new).clone())
    }
}

type Call = (&'static str, Value, Option<String>);
type Rule = Arc<dyn Fn(&AccessArgs) -> Access + Send + Sync>;

#[derive(Clone, Default)]
struct Shared {
    calls: Arc<Mutex<Vec<Call>>>,
    refuses: Arc<AtomicBool>,
    rules: Arc<Mutex<BTreeMap<&'static str, Rule>>>,
    stores: Arc<AtomicBool>,
}

impl Shared {
    fn calls(&self) -> Vec<Call> {
        std::mem::take(&mut self.calls.lock().unwrap())
    }

    fn rule(
        &self,
        name: &'static str,
        rule: impl Fn(&AccessArgs) -> Access + Send + Sync + 'static,
    ) {
        self.rules.lock().unwrap().insert(name, Arc::new(rule));
    }

    fn access(&self, name: &'static str) -> impl Fn(AccessArgs) -> Access + use<> {
        let rules = self.rules.clone();
        move |args: AccessArgs| {
            let rule = rules.lock().unwrap().get(name).cloned();
            rule.map_or(Access::Allow, |rule| rule(&args))
        }
    }
}

struct Site {
    cms: Cms,
    db: Kept,
    directory: PathBuf,
    shared: Shared,
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

const CARD: &[&str] = &["card"];
const TINY: &[&str] = &["tiny"];

impl Site {
    async fn new(name: &str) -> Self {
        Self::with(name, |media| media).await
    }

    async fn with(name: &str, change: impl FnOnce(Collection) -> Collection) -> Self {
        let directory = env::temp_dir().join(format!("history_{name}_{}", process::id()));
        let (db, shared) = (Kept::default(), Shared::default());
        let config = config(&db, &directory, &shared, CARD, None, change);
        let cms = start_with(config, Start::Command).await.unwrap();
        Self {
            cms,
            db,
            directory,
            shared,
        }
    }

    async fn restart(&mut self, variants: &'static [&'static str], owner: Option<&'static str>) {
        let config = config(
            &self.db,
            &self.directory,
            &self.shared,
            variants,
            owner,
            |media| media,
        );
        self.cms = start_with(config, Start::Command).await.unwrap();
    }

    async fn create(&self, data: Document, file: File) -> Document {
        let args = Create::new("media", data).file(file).override_access(true);
        self.cms.create(args).await.unwrap()
    }

    async fn update(&self, id: &Id, data: Document, file: Option<File>) -> Result<Document> {
        let mut args = UpdateById::new("media", id.clone(), data).override_access(true);
        args.file = file;
        self.cms.update_by_id(args).await
    }

    async fn restore(&self, version: &Document) -> Result<Document> {
        let args = RestoreVersion::new("media", version.id().unwrap()).override_access(true);
        self.cms.restore_version(args).await
    }

    async fn stored(&self, id: &Id) -> Option<Document> {
        let find = FindOne::new("media").filter(field("id").equals(id.clone()));
        let found = self.cms.db.find_one(&DbContext::default(), find).await;
        found.unwrap()
    }

    async fn versions(&self) -> Vec<Document> {
        let find = Find::new("media").sort(["id"]);
        let found = self.cms.db.find_versions(&DbContext::default(), find).await;
        found.unwrap().docs
    }

    async fn change_version(&self, version: &Document, changes: Document) {
        let mut data = version
            .get("version")
            .and_then(Value::as_object)
            .cloned()
            .unwrap();
        data.extend(changes);
        let mut update = UpdateVersion::new("media", document! { "version": data });
        update.id = version.id();
        let ctx = DbContext::default();
        self.cms.db.update_version(&ctx, update).await.unwrap();
    }

    fn names(&self) -> Vec<String> {
        let entries = fs::read_dir(&self.directory).into_iter().flatten();
        let mut names: Vec<_> = entries
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn read(&self, name: &Value) -> Vec<u8> {
        fs::read(self.directory.join(name.as_str().unwrap())).unwrap()
    }

    async fn send(&self, method: Method, path: &str, body: Value) -> Response {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", "application/json");
        let request = request.body(Body::from(Bytes::from(body.to_string())));
        handle(&self.cms, request.unwrap()).await
    }

    async fn get(&self, path: &str) -> (StatusCode, Bytes) {
        let response = self.send(Method::GET, path, Value::Null).await;
        let (head, body) = response.into_parts();
        (head.status, body.collect(usize::MAX).await.unwrap())
    }

    async fn status(&self, path: &str) -> u16 {
        self.get(path).await.0.as_u16()
    }

    async fn settle(&self) {
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
    }

    async fn first(&self, name: &str) -> (Id, Document) {
        let data = document! { "alt": "old", "_transforms": { "crop": crop(80) } };
        let doc = self.create(data, png(name, 160)).await;
        let version = self.versions().await.pop().unwrap();
        self.shared.calls();
        (doc.id().unwrap(), version)
    }

    async fn replaced(&self) -> (Id, Document) {
        let (id, version) = self.first("old.png").await;
        let data = document! { "alt": "new", "_transforms": { "crop": crop(40) } };
        self.update(&id, data, Some(png("new.png", 90)))
            .await
            .unwrap();
        self.shared.calls();
        let versions = self.versions().await;
        let version = versions.into_iter().find(|kept| kept.id() == version.id());
        (id, version.unwrap())
    }
}

fn plain(
    db: &Kept,
    directory: &Path,
    shared: &Shared,
    change: impl FnOnce(Collection) -> Collection,
) -> Config {
    let media = Collection::new("media")
        .authorship(false)
        .versions(true)
        .upload(Upload::new().static_dir(directory.to_str().unwrap()))
        .field(text("alt").localized())
        .field(text("note"))
        .read_access(shared.access("read"))
        .read_versions_access(shared.access("read_versions"))
        .update_access(shared.access("update"))
        .delete_access(shared.access("delete"));
    Config::new("secret", db.clone())
        .collection(change(media))
        .localization(Localization::new(vec!["en".into(), "de".into()], "en"))
}

fn config(
    db: &Kept,
    directory: &Path,
    shared: &Shared,
    variants: &'static [&'static str],
    owner: Option<&'static str>,
    change: impl FnOnce(Collection) -> Collection,
) -> Config {
    let mut config = plain(db, directory, shared, change);
    let transformers = &mut config.settings.upload.transformers;
    transformers.push(at_upload(shared));
    transformers.push(at_request(
        shared,
        if owner.is_none() { variants } else { &[] },
    ));
    if let Some(mime_type) = owner {
        let other = owns("other", mime_type, variants)
            .can_transform(|_: CanTransformArgs| false)
            .handle_request(|_: TransformRequestArgs| TransformedRequest::default());
        transformers.push(other);
    }
    config
}

fn owns(
    slug: &'static str,
    mime_type: &str,
    variants: &'static [&'static str],
) -> UploadTransformer {
    let transformer = UploadTransformer::new(slug).mime_types([mime_type]);
    transformer.init(move |config: Config| {
        let sizes = variants.iter().map(|name| ImageSize::new(*name)).collect();
        register_upload_variants(config, slug, [("media", sizes)])
    })
}

fn at_upload(shared: &Shared) -> UploadTransformer {
    let stores = shared.stores.clone();
    UploadTransformer::new("at-upload")
        .mime_types(["image/png"])
        .can_transform(move |args: CanTransformArgs| {
            let is_upload = args.operation == TransformOperation::Upload;
            claims(is_upload && stores.load(Ordering::Relaxed))
        })
        .transform_file(|args: TransformFileArgs| {
            let width = args
                .doc
                .at("_transforms.crop.width")
                .and_then(Value::as_u64);
            let file = width.map(|width| png("old-card.png", width as u32));
            TransformedFile {
                file,
                ..TransformedFile::default()
            }
        })
}

fn at_request(shared: &Shared, variants: &'static [&'static str]) -> UploadTransformer {
    let (calls, refuses) = (shared.calls.clone(), shared.refuses.clone());
    let transformer = owns("at-request", "image/png", variants);
    transformer
        .can_transform(move |args: CanTransformArgs| {
            let is_wanted = match args.purpose {
                Some(TransformPurpose::PersistedDefault) => true,
                _ => args.req.query.contains_key("w"),
            };
            let is_request = args.operation == TransformOperation::Request;
            TransformPlan {
                options: Some(match args.purpose {
                    Some(TransformPurpose::PersistedDefault) => "saved".into(),
                    _ => "asked".into(),
                }),
                ..claims(is_request && is_wanted && !refuses.load(Ordering::Relaxed))
            }
        })
        .handle_request(move |args: TransformRequestArgs| {
            let is_saved = args.options == Some("saved".into());
            let purpose = if is_saved { "saved" } else { "asked" };
            let crop = args.doc.at("_transforms.crop").cloned().unwrap_or_default();
            let call = (purpose, crop["width"].clone(), args.variant_name.clone());
            calls.lock().unwrap().push(call);
            async move {
                if args.req.query.contains_key("sign") {
                    let focus = &args.doc["_transforms"]["focalPoint"];
                    let place = format!("https://images.example.test/{focus}");
                    let mut response = Response::new(Body::Empty);
                    *response.status_mut() = StatusCode::FOUND;
                    response
                        .headers_mut()
                        .insert(LOCATION, place.parse().unwrap());
                    return Ok(TransformedRequest {
                        is_complete: true,
                        response: Some(response),
                    });
                }
                let source = if is_saved {
                    &args.original_file
                } else {
                    &args.source_file
                };
                let source = source
                    .call(())
                    .await?
                    .into_body()
                    .collect(usize::MAX)
                    .await?;
                let body = [&source[..], format!("|{purpose}").as_bytes()].concat();
                let response = Response::new(Body::from(Bytes::from(body)));
                Ok::<_, Error>(TransformedRequest {
                    is_complete: false,
                    response: Some(response),
                })
            }
        })
}

fn claims(can_transform: bool) -> TransformPlan {
    TransformPlan {
        can_transform,
        handled_transform_keys: vec!["crop".into()],
        options: None,
    }
}

fn crop(side: u32) -> Value {
    json!({ "x": 0, "y": 0, "width": side, "height": side })
}

fn png(name: &str, side: u32) -> File {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    data.extend([side.to_be_bytes(), side.to_be_bytes()].concat());
    data.extend(b"\x08\x06\0\0\0");
    File {
        name: name.into(),
        mimetype: "image/png".into(),
        size: data.len() as u64,
        data: data.into(),
        ..File::default()
    }
}

fn built(side: u32, stages: &str) -> Bytes {
    [&png("", side).data[..], stages.as_bytes()].concat().into()
}

fn address(version: &Document, path: &str) -> String {
    let name = version.at(path).and_then(Value::as_str).unwrap();
    let id = &version["id"];
    format!("/api/media/file/{name}?version={id}")
}

fn is_empty(doc: &Document, path: &str) -> bool {
    doc.at(path).is_none_or(Value::is_null)
}

const NO_FILE: &str = "No compatible transformer can restore the file at request time.";
const NO_VARIANTS: &str = "No compatible transformer can restore the configured file variants.";

#[tokio::test]
async fn files_built_on_request_are_restored_if_the_config_still_builds_them() {
    let mut site = Site::new("restore").await;
    let (id, version) = site.replaced().await;
    assert_eq!(version.at("version._stored"), Some(&json!(false)));
    assert_eq!(
        version.at("version.variants.card._stored"),
        Some(&json!(false))
    );
    let before = (site.names(), site.stored(&id).await, site.versions().await);
    for (owner, refuses, message) in [
        (None, true, NO_FILE),
        (Some("image/png"), false, NO_VARIANTS),
        (Some("video/mp4"), false, NO_VARIANTS),
    ] {
        site.restart(CARD, owner).await;
        site.shared.refuses.store(refuses, Ordering::Relaxed);
        let error = site.restore(&version).await.unwrap_err();
        assert_eq!(
            (error.status, &*error.message),
            (StatusCode::BAD_REQUEST, message)
        );
        let after = (site.names(), site.stored(&id).await, site.versions().await);
        assert_eq!(after, before);
    }

    site.restart(TINY, None).await;
    let restored = site.restore(&version).await.unwrap();
    assert_eq!(restored["_stored"], false);
    assert_eq!(restored["_transforms"]["crop"], crop(80));
    let stored = site.stored(&id).await.unwrap();
    for doc in [&restored, &stored] {
        assert!(is_empty(doc, "variants.card.filename") && is_empty(doc, "variants.card._stored"));
    }

    let latest = site.versions().await.pop().unwrap();
    site.restart(CARD, None).await;
    let restored = site.restore(&latest).await.unwrap();
    let card = &restored["variants"]["card"];
    assert_eq!(card["_stored"], false);
    assert!(card["filename"].is_string());
    for name in ["filesize", "height", "width"] {
        assert!(card[name].is_null());
    }
    assert_eq!(site.shared.calls(), []);
    let url = restored["url"].as_str().unwrap();
    assert_eq!(site.get(url).await, (StatusCode::OK, built(160, "|saved")));
    let original = &restored["original"]["filename"];
    assert_eq!(site.read(original), png("", 160).data);
    assert_ne!(Some(original), version.at("version.original.filename"));
}

#[tokio::test]
async fn a_size_built_on_request_keeps_its_name_when_the_crop_is_reset() {
    let site = Site::with("reset", |media| media.versions(false)).await;
    let data = document! { "_transforms": { "crop": crop(80) } };
    let created = site.create(data, png("old.png", 160)).await;
    let card = json!("old-card.png");
    assert_eq!(created.at("variants.card.filename"), Some(&card));
    let data = document! { "_transforms": { "focalPoint": { "x": 10, "y": 0 } } };
    let updated = site.update(&created.id().unwrap(), data, None).await;
    let updated = updated.unwrap();
    assert!(is_empty(&updated, "_stored"));
    assert_eq!(updated.at("variants.card.filename"), Some(&card));
}

#[tokio::test]
async fn a_size_that_a_version_never_had_may_be_missing() {
    let mut site = Site::new("never").await;
    site.restart(&[], None).await;
    let (_, version) = site.replaced().await;
    assert!(is_empty(&version, "version.variants.card.filename"));
    site.restart(CARD, Some("image/png")).await;
    let restored = site.restore(&version).await.unwrap();
    assert_eq!(restored["_stored"], false);
    assert_eq!(restored["_transforms"]["crop"], crop(80));
    assert!(is_empty(&restored, "variants.card.filename"));
    assert_eq!(site.shared.calls(), []);
}

#[tokio::test]
async fn a_stored_file_stays_stored_when_it_is_restored() {
    let mut site = Site::new("stored").await;
    site.shared.stores.store(true, Ordering::Relaxed);
    let (id, version) = site.first("old.png").await;
    site.shared.stores.store(false, Ordering::Relaxed);
    let changed = document! { "_transforms": { "crop": crop(40) } };
    site.update(&id, changed, None).await.unwrap();
    assert_ne!(version.at("version._stored"), Some(&json!(false)));
    assert_eq!(version.at("version.filename"), Some(&json!("old-card.png")));
    assert_eq!(
        version.at("version.original.filename"),
        Some(&json!("old.png"))
    );

    site.shared.refuses.store(true, Ordering::Relaxed);
    let before = (site.names(), site.stored(&id).await, site.versions().await);
    let error = site.restore(&version).await.unwrap_err();
    assert_eq!(
        (error.status, &*error.message),
        (StatusCode::BAD_REQUEST, NO_VARIANTS)
    );
    let after = (site.names(), site.stored(&id).await, site.versions().await);
    assert_eq!(after, before);

    site.restart(TINY, None).await;
    let restored = site.restore(&version).await.unwrap();
    assert_ne!(restored["_stored"], false);
    assert_eq!(site.read(&restored["filename"]), png("", 80).data);
    assert!(is_empty(&restored, "variants.card.filename"));

    site.restart(CARD, None).await;
    site.shared.refuses.store(false, Ordering::Relaxed);
    let restored = site.restore(&version).await.unwrap();
    assert_eq!(site.read(&restored["filename"]), png("", 80).data);
    let card = &restored["variants"]["card"];
    assert_eq!(card["_stored"], false);
    assert_ne!(card["filename"], restored["filename"]);
    assert_ne!(card["filename"], restored["original"]["filename"]);
    let path = format!("/api/media/file/{}", card["filename"].as_str().unwrap());
    assert_eq!(
        site.get(&path).await,
        (StatusCode::OK, built(160, "|saved"))
    );
}

#[tokio::test]
async fn an_old_version_is_built_with_its_own_edits() {
    let mut site = Site::new("old").await;
    let (_, version) = site.replaced().await;
    let modes = Arc::new(Mutex::new(Vec::new()));
    let seen = modes.clone();
    site.shared.rule("read", move |args| {
        seen.lock().unwrap().push(args.req.is_file_transform);
        Access::Allow
    });
    let before = (site.names(), site.versions().await);
    let path = address(&version, "version.filename");
    assert_eq!(
        site.get(&path).await,
        (StatusCode::OK, built(160, "|saved"))
    );
    assert_eq!(site.shared.calls(), [("saved", json!(80), None)]);
    let modes = std::mem::take(&mut *modes.lock().unwrap());
    assert!(!modes.is_empty() && !modes.contains(&true));
    assert_eq!((site.names(), site.versions().await), before);

    let answer = site.get(&format!("{path}&w=20")).await;
    assert_eq!(answer, (StatusCode::OK, built(160, "|saved|asked")));
    let calls = [("saved", json!(80), None), ("asked", json!(80), None)];
    assert_eq!(site.shared.calls(), calls);

    let card = address(&version, "version.variants.card.filename");
    assert_eq!(site.status(&card).await, 200);
    let calls = [("saved", json!(80), Some("card".into()))];
    assert_eq!(site.shared.calls(), calls);
    site.restart(&[], None).await;
    assert_eq!(site.status(&card).await, 500);
    assert_eq!(site.shared.calls(), []);
}

#[tokio::test]
async fn the_original_of_an_old_version_keeps_its_own_address() {
    let site = Site::new("shared").await;
    let (_, version) = site.first("shared.png").await;
    let find = cargohold::FindVersionById::new("media", version.id().unwrap());
    let version = site
        .cms
        .find_version_by_id(find.override_access(true))
        .await;
    let version = version.unwrap().unwrap();
    assert_eq!(
        version.at("version.filename"),
        version.at("version.original.filename")
    );
    for (path, is_original, body) in [
        ("version.url", false, built(160, "|saved")),
        ("version.original.url", true, png("", 160).data),
    ] {
        let url = version.at(path).and_then(Value::as_str).unwrap();
        assert!(url.contains("version="));
        assert_eq!(url.contains("original=true"), is_original);
        for query in ["&prefix=", "&prefix=&w=50"] {
            let (status, found) = site.get(&format!("{url}{query}")).await;
            assert_eq!(status, StatusCode::OK);
            assert!(found.starts_with(&body));
        }
    }
    let saved = site
        .shared
        .calls()
        .into_iter()
        .filter(|call| call.0 == "saved");
    assert_eq!(saved.count(), 2);
}

#[tokio::test]
async fn an_old_version_needs_access_in_the_requested_language() {
    let site = Site::new("access").await;
    let (id, version) = site.replaced().await;
    let path = address(&version, "version.filename");
    let german = UpdateById::new("media", id.clone(), document! { "alt": "neu" }).locale("de");
    site.cms
        .update_by_id(german.override_access(true))
        .await
        .unwrap();
    let texts = json!({ "en": "old", "de": "alt" });
    site.change_version(&version, document! { "alt": texts })
        .await;

    let deny = |_: &AccessArgs| Access::Deny;
    for (rule, filter) in [
        ("read", field("alt").equals("new")),
        ("read_versions", field("version.alt").equals("old")),
    ] {
        site.shared
            .rule(rule, move |_| Access::Where(filter.clone()));
        assert_eq!(site.status(&format!("{path}&locale=de")).await, 403);
        assert_eq!(site.shared.calls(), []);
        assert_eq!(site.status(&format!("{path}&locale=en")).await, 200);
        assert_eq!(site.shared.calls().len(), 1);
        site.shared.rule(rule, deny);
        assert_eq!(site.status(&path).await, 403);
        site.shared.rule(rule, |_| Access::Allow);
    }

    site.shared
        .rule("read", |args| match args.req.is_file_transform {
            true => Access::Allow,
            false => Access::Deny,
        });
    let card = address(&version, "version.variants.card.filename");
    assert_eq!(site.status(&card).await, 403);
    assert_eq!(site.status(&format!("{card}&w=20")).await, 403);
    assert_eq!(site.shared.calls(), []);
}

#[tokio::test]
async fn read_access_also_counts_for_the_fields_of_an_old_version() {
    let change = |mut media: Collection| {
        media.access.read_versions = None;
        media
    };
    let site = Site::with("inherited", change).await;
    let (id, version) = site.replaced().await;
    let path = address(&version, "version.filename");
    assert_eq!(site.status(&path).await, 200);
    site.shared.calls();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let ids = seen.clone();
    site.shared.rule("read", move |args| {
        ids.lock().unwrap().push(args.id.clone());
        Access::Where(field("alt").equals("new"))
    });
    assert_eq!(site.status(&path).await, 403);
    assert_eq!(*seen.lock().unwrap(), [Some(id.clone()), Some(id)]);
    assert_eq!(site.shared.calls(), []);
}

#[tokio::test]
async fn a_size_is_built_from_the_original() {
    let site = Site::new("size").await;
    for (transforms, width) in [
        (json!({ "crop": crop(80) }), json!(80)),
        (Value::Null, Value::Null),
    ] {
        let data = document! { "_transforms": transforms };
        let doc = site.create(data, png("photo.png", 160)).await;
        site.shared.calls();
        let url = doc["variants"]["card"]["url"].as_str().unwrap();
        assert_eq!(site.get(url).await, (StatusCode::OK, built(160, "|saved")));
        assert_eq!(
            site.shared.calls(),
            [("saved", width.clone(), Some("card".into()))]
        );
        if width.is_null() {
            continue;
        }
        let url = doc["url"].as_str().unwrap();
        assert_eq!(site.get(url).await, (StatusCode::OK, built(160, "|saved")));
        assert_eq!(site.shared.calls(), [("saved", width, None)]);
        let url = doc["original"]["url"].as_str().unwrap();
        assert!(url.ends_with("?original=true"));
        assert_eq!(site.get(url).await, (StatusCode::OK, png("", 160).data));
        assert_eq!(site.shared.calls(), []);
    }
}

#[tokio::test]
async fn a_signed_address_needs_no_file() {
    let site = Site::new("signed").await;
    let edits = |x: u32| document! { "_transforms": { "crop": crop(80), "focalPoint": { "x": x, "y": 25 } } };
    let doc = site.create(edits(75), png("photo.png", 160)).await;
    fs::remove_file(site.directory.join("photo.png")).unwrap();
    let url = doc["variants"]["card"]["url"].as_str().unwrap();
    let path = format!("{url}?w=20&sign=1");
    let sign = async || {
        let response = site.send(Method::GET, &path, Value::Null).await;
        assert_eq!(response.status(), StatusCode::FOUND);
        response.headers()[LOCATION].to_str().unwrap().to_owned()
    };
    assert!(sign().await.ends_with(r#"/{"x":75,"y":25}"#));
    site.update(&doc.id().unwrap(), edits(25), None)
        .await
        .unwrap();
    assert!(sign().await.ends_with(r#"/{"x":25,"y":25}"#));
    let calls = site.shared.calls();
    assert_eq!(calls, vec![("saved", json!(80), Some("card".into())); 2]);

    site.shared
        .rule("read", |args| match args.req.is_file_transform {
            true => Access::Deny,
            false => Access::Allow,
        });
    assert_eq!(site.status(&path).await, 403);
    assert_eq!(site.shared.calls(), []);
}

#[tokio::test]
async fn a_size_that_is_gone_from_the_config_stays_with_its_version() {
    let mut site = Site::new("gone").await;
    let small = owns("small", "image/png", &["small"])
        .transform_file(|_: TransformFileArgs| TransformedFile::default())
        .transform_variant(|_: TransformVariantArgs| {
            TransformedVariant::from(png("small.png", 10))
        });
    let mut config = plain(&site.db, &site.directory, &site.shared, |media| media);
    config.settings.upload.transformers.push(small);
    site.cms = start_with(config, Start::Command).await.unwrap();
    let doc = site.create(Document::new(), png("size.png", 160)).await;
    let id = doc.id().unwrap();
    let version = site.versions().await.pop().unwrap();
    let path = address(&version, "version.variants.small.filename");
    let answer = (StatusCode::OK, png("", 10).data);
    assert_eq!(site.get(&path).await, answer);
    site.update(&id, Document::new(), Some(png("size.png", 90)))
        .await
        .unwrap();
    site.settle().await;
    let version = site.versions().await.remove(0);
    let path = address(&version, "version.variants.small.filename");
    assert_eq!(site.get(&path).await, answer);

    site.restart(TINY, None).await;
    let restored = site.restore(&version).await.unwrap();
    site.settle().await;
    assert!(is_empty(&restored, "variants.small.filename"));
    assert_eq!(site.read(&restored["filename"]), png("", 160).data);
    assert_eq!(site.get(&path).await, answer);
}

#[tokio::test]
async fn access_is_checked_before_a_missing_file_is_reported() {
    let site = Site::new("missing").await;
    let doc = site.create(Document::new(), png("a.png", 9)).await;
    let id = doc.id().unwrap();
    let version = site.versions().await.pop().unwrap();
    let path = address(&version, "version.filename");
    let paths = [
        path.clone(),
        format!("/api/media/file/missing.png?version={}", version["id"]),
        format!("{path}&prefix=wrong"),
        "/api/media/file/a.png?version=999".into(),
    ];
    for rule in ["read", "read_versions"] {
        site.shared.rule(rule, |_| Access::Deny);
        for path in &paths {
            assert_eq!(site.status(path).await, 403, "{rule} {path}");
        }
        site.shared.rule(rule, |_| Access::Allow);
    }
    let own = id.clone();
    site.shared
        .rule("read", move |args| (args.id.as_ref() == Some(&own)).into());
    assert_eq!(site.status(&path).await, 200);
    site.shared.rule("read", |_| Access::Allow);
    for (path, status) in paths.iter().zip([200, 404, 404, 404]) {
        assert_eq!(site.status(path).await, status, "{path}");
    }

    let name = "unsafe\\name.png";
    let url = "/api/media/file/unsafe%5Cname.png";
    let changes = document! { "filename": name, "url": url };
    site.change_version(&version, changes).await;
    let path = format!("{url}?version={}", version["id"]);
    site.shared.rule("read_versions", |_| Access::Deny);
    assert_eq!(site.status(&path).await, 403);
    site.shared.rule("read_versions", |_| Access::Allow);
    assert_eq!(site.status(&path).await, 500);
}

#[tokio::test]
async fn the_file_of_the_latest_draft_is_served() {
    for has_transformers in [false, true] {
        let name = format!("draft_{has_transformers}");
        let drafts = |media: Collection| media.drafts(true);
        let mut site = Site::with(&name, drafts).await;
        if !has_transformers {
            let config = plain(&site.db, &site.directory, &site.shared, drafts);
            site.cms = start_with(config, Start::Command).await.unwrap();
        }
        let data = document! { "_status": "published", "note": "published" };
        let published = site.create(data, png("a.png", 9)).await;
        let draft = async |note: &str, file: File| {
            let id = published.id().unwrap();
            let args = UpdateById::new("media", id, document! { "note": note }).file(file);
            let args = args.draft(true).override_access(true);
            site.cms.update_by_id(args).await.unwrap()
        };
        let prior = draft("prior", png("b.png", 10)).await;
        let latest = draft("latest", png("c.png", 11)).await;
        let path = |doc: &Document| format!("/api/media/file/{}", doc.text("filename").unwrap());
        let (published, prior, latest) = (path(&published), path(&prior), path(&latest));
        let missing = "/api/media/file/missing.png".to_owned();
        for (rule, expected) in [
            (
                Access::Where(field("note").equals("latest")),
                [403, 403, 200, 403],
            ),
            (Access::Allow, [200, 404, 200, 404]),
            (
                Access::Where(field("note").equals("published")),
                [200, 403, 403, 403],
            ),
            (Access::Deny, [403; 4]),
        ] {
            let label = format!("{has_transformers} {rule:?}");
            site.shared.rule("read", move |_| rule.clone());
            for (path, status) in [&published, &prior, &latest, &missing]
                .into_iter()
                .zip(expected)
            {
                assert_eq!(site.status(path).await, status, "{label} {path}");
            }
        }
        site.shared.rule("read", |_| Access::Allow);
        assert_eq!(site.get(&latest).await.1, png("", 11).data);
    }
}

#[tokio::test]
async fn a_renamed_file_in_a_folder_keeps_its_old_address_in_the_history() {
    let site = Site::new("folder").await;
    let name = "folder/shared.png";
    let data = png("", 9).data;
    fs::create_dir_all(site.directory.join("folder")).unwrap();
    fs::write(site.directory.join(name), &data).unwrap();
    let doc = document! {
        "filename": name, "filesize": data.len(), "mimeType": "image/png",
        "url": "/api/media/file/folder%2Fshared.png",
    };
    let (db, ctx) = (&site.cms.db, DbContext::default());
    let created = db
        .create(&ctx, db::Create::new("media", doc.clone()))
        .await
        .unwrap();
    let id = created.id().unwrap();
    let version = CreateVersion::new("media", id.clone(), doc);
    let version = db.create_version(&ctx, version).await.unwrap();
    let mut rename = RenameFile::new("media", id, "renamed.png");
    rename.override_access = true;
    let renamed = site.cms.rename_file(rename).await.unwrap();
    assert_eq!(renamed["filename"], "folder/renamed.png");
    assert_eq!(renamed["original"]["filename"], renamed["filename"]);
    assert_eq!(site.read(&renamed["filename"]), data);
    site.settle().await;
    let path = format!(
        "/api/media/file/folder%2Fshared.png?version={}",
        version["id"]
    );
    assert_eq!(site.get(&path).await, (StatusCode::OK, data));
}

#[tokio::test]
async fn an_update_without_a_file_leaves_an_older_document_as_it_is() {
    let site = Site::new("older").await;
    let url = "/api/media/file/a.png";
    let doc = document! {
        "filename": "a.png", "filesize": 24, "mimeType": "image/png", "url": url,
    };
    let (db, ctx) = (&site.cms.db, DbContext::default());
    let created = db.create(&ctx, db::Create::new("media", doc)).await;
    let id = created.unwrap().id().unwrap();
    let data = document! { "note": "new" };
    site.update(&id, data, None).await.unwrap();
    let stored = site.stored(&id).await.unwrap();
    assert_eq!(
        (&stored["note"], &stored["url"]),
        (&"new".into(), &url.into())
    );
    assert!(is_empty(&stored, "original.filename"));
}

#[tokio::test]
async fn a_rename_needs_update_access() {
    let site = Site::new("denied").await;
    let doc = site.create(Document::new(), png("a.png", 9)).await;
    site.shared.rule("update", |_| Access::Deny);
    let mut rename = RenameFile::new("media", doc.id().unwrap(), "b.png");
    rename.override_access = false;
    let error = site.cms.rename_file(rename).await.unwrap_err();
    assert_eq!(error.status, StatusCode::FORBIDDEN);
    let path = format!("/api/media/{}/rename", doc["id"]);
    let response = site
        .send(Method::POST, &path, json!({ "filename": "b.png" }))
        .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let rename = format!(
        r#"mutation {{ renameFileMedia(id: {}, filename: "b.png") {{ filename }} }}"#,
        doc["id"]
    );
    let response = site
        .send(Method::POST, "/api/graphql", json!({ "query": rename }))
        .await;
    let body = response.into_body().collect(usize::MAX).await.unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["errors"][0]["extensions"]["name"], "Forbidden");
    assert_eq!(site.names(), ["a.png"]);
}

#[tokio::test]
async fn files_go_with_deleted_documents_although_a_hook_fails() {
    let change = |media: Collection| {
        media
            .before_delete(|args: BeforeDeleteArgs| fails(args.id == Id::Number(3), "before"))
            .after_delete(|args: AfterDeleteArgs| fails(args.id == Id::Number(2), "after"))
    };
    let site = Site::with("deleted", change).await;
    let first = site.create(Document::new(), png("a.png", 9)).await;
    let new = Some(png("b.png", 10));
    site.update(&first.id().unwrap(), Document::new(), new)
        .await
        .unwrap();
    for name in ["c.png", "d.png"] {
        site.create(Document::new(), png(name, 11)).await;
    }
    assert_eq!(site.names(), ["a-1.png", "b.png", "c.png", "d.png"]);
    let delete = Delete::new("media").filter(field("id").exists(true));
    let result = site.cms.delete(delete.override_access(true)).await.unwrap();
    site.settle().await;
    let errors = result.errors.iter();
    let mut errors: Vec<_> = errors.map(|error| (&*error.message, &error.id)).collect();
    errors.sort();
    let expected = [("after", &Id::Number(2)), ("before", &Id::Number(3))];
    assert_eq!(errors, expected);
    assert_eq!(site.names(), ["d.png"]);
    let parents = site.versions().await;
    let parents: Vec<_> = parents
        .iter()
        .map(|version| version["parent"].clone())
        .collect();
    assert_eq!(parents, [3]);
}

fn fails(is_wrong: bool, message: &str) -> Result<()> {
    match is_wrong {
        true => Err(Error::api(message, StatusCode::BAD_REQUEST)),
        false => Ok(()),
    }
}

#[tokio::test]
async fn files_are_removed_after_everything_around_the_delete_has_ended() {
    let shared = Arc::new(Mutex::new((None::<Cms>, Vec::new())));
    let (inner, directory) = (shared.clone(), env::temp_dir());
    let directory = directory.join(format!("history_outer_{}", process::id()));
    let change = move |media: Collection| {
        media
            .before_change(move |args: BeforeChangeArgs| {
                let (inner, directory) = (inner.clone(), directory.clone());
                async move {
                    if args.data.text("alt") != Some("outer") {
                        return Ok::<_, Error>(());
                    }
                    let cms = inner.lock().unwrap().0.clone().unwrap();
                    let mut delete = DeleteById::new("media", 1).override_access(true);
                    delete.disable_transaction = true;
                    delete.request.req = Some(args.req.clone());
                    cms.delete_by_id(delete).await?;
                    let is_there = directory.join("a.png").exists();
                    inner.lock().unwrap().1.push(is_there);
                    Ok(())
                }
            })
            .after_change(|args: AfterChangeArgs| {
                fails(args.doc.text("alt") == Some("outer"), "outer")
            })
            .after_operation(|args: AfterOperationArgs| {
                let is_last = args.operation == HookOperation::DeleteById;
                fails(is_last && args.req.query.contains_key("fail"), "late")
            })
    };
    let site = Site::with("outer", change).await;
    shared.lock().unwrap().0 = Some(site.cms.clone());
    site.create(Document::new(), png("a.png", 9)).await;
    let outer = site.create(Document::new(), png("b.png", 9)).await;
    let id = outer.id().unwrap();
    let mut args = UpdateById::new("media", id.clone(), document! { "alt": "outer" });
    args = args.override_access(true);
    args.disable_transaction = true;
    let error = site.cms.update_by_id(args).await.unwrap_err();
    assert_eq!(error.message, "outer");
    site.settle().await;
    assert_eq!(shared.lock().unwrap().1, [true]);
    assert_eq!(site.stored(&Id::Number(1)).await, None);
    assert_eq!(site.names(), ["b.png"]);

    let path = format!("/api/media/{}?fail=1", outer["id"]);
    let response = site.send(Method::DELETE, &path, Value::Null).await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    site.settle().await;
    assert_eq!(site.stored(&id).await, None);
    assert_eq!(site.versions().await, Vec::<Document>::new());
    assert_eq!(site.names(), [""; 0]);
    shared.lock().unwrap().0 = None;
}

#[tokio::test]
async fn a_file_goes_with_the_last_version_that_names_it() {
    let versions = |media: Collection| {
        media.versions(CollectionVersions {
            max_per_doc: 3,
            ..CollectionVersions::default()
        })
    };
    let site = Site::with("pruned", versions).await;
    let doc = site.create(Document::new(), png("a.png", 9)).await;
    let id = doc.id().unwrap();
    site.update(&id, Document::new(), Some(png("b.png", 10)))
        .await
        .unwrap();
    for count in [2, 3] {
        site.settle().await;
        assert_eq!(site.names(), ["a-1.png", "b.png"]);
        assert_eq!(site.versions().await.len(), count);
        site.update(&id, Document::new(), None).await.unwrap();
    }
    site.settle().await;
    assert_eq!(site.versions().await.len(), 3);
    assert_eq!(site.names(), ["b.png"]);
}

#[tokio::test]
async fn edits_are_planned_and_saved_with_the_right_file() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sizes = seen.clone();
    let hook = move |args: BeforeChangeArgs| {
        let size = ["height", "width"].map(|name| args.data.get(name).cloned());
        sizes.lock().unwrap().push(size);
    };
    let mut site = Site::with("edits", |media| media).await;
    let mut config = plain(&site.db, &site.directory, &site.shared, |media| {
        media.before_change(hook)
    });
    let plans = Arc::new(Mutex::new(Vec::new()));
    let (planned, run) = (plans.clone(), plans.clone());
    let convert = UploadTransformer::new("convert")
        .mime_types(["image/png"])
        .can_transform(move |args: CanTransformArgs| {
            planned
                .lock()
                .unwrap()
                .push(args.doc.get("mimeType").cloned());
            claims(true)
        })
        .transform_file(move |args: TransformFileArgs| {
            let transforms =
                [&args.doc, &args.original_doc].map(|doc| doc.get("_transforms").cloned());
            run.lock().unwrap().extend(transforms);
            let file = png("a.png", 80);
            let text = [&file.data[..8], b"converted"].concat();
            let mut result = TransformedFile {
                file: Some(file),
                ..TransformedFile::default()
            };
            if args.doc.text("alt") == Some("text") {
                result.file = Some(File {
                    name: "a.txt".into(),
                    mimetype: "text/plain".into(),
                    size: text.len() as u64,
                    data: "converted".into(),
                    ..File::default()
                });
            }
            result
        });
    config.settings.upload.transformers.push(convert);
    site.cms = start_with(config, Start::Command).await.unwrap();
    let doc = site
        .create(
            document! { "_transforms": { "crop": crop(80) } },
            png("a.png", 160),
        )
        .await;
    assert_eq!(*seen.lock().unwrap(), [[Some(json!(80)), Some(json!(80))]]);
    plans.lock().unwrap().clear();
    let copy = Duplicate::new("media", doc.id().unwrap()).override_access(true);
    let copy = site.cms.duplicate(copy).await.unwrap();
    assert_eq!(copy["_transforms"], Value::Null);
    let expected = [Some("image/png".into()), None, None];
    assert_eq!(
        plans
            .lock()
            .unwrap()
            .iter()
            .map(|plan| plan.clone().filter(|value| !value.is_null()))
            .collect::<Vec<_>>(),
        expected
    );

    let doc = site
        .create(document! { "alt": "text" }, png("c.png", 160))
        .await;
    assert_eq!(doc["mimeType"], "text/plain");
    plans.lock().unwrap().clear();
    let data = document! { "_transforms": { "crop": crop(80) } };
    site.update(&doc.id().unwrap(), data, None).await.unwrap();
    assert_eq!(plans.lock().unwrap()[0], Some("image/png".into()));
}
