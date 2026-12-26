use std::{
    env, fs,
    path::PathBuf,
    process,
    sync::{Arc, Mutex},
};

use bytes::Bytes;
use cargohold::{
    AccessArgs, BeforeChangeArgs, BeforeValidateArgs, Body, CanTransformArgs, Cms, Collection,
    Config, Count, Create, DeleteById, Document, DocumentExt, Duplicate, Error, File, ImageSize,
    LocalApi, Memory, RequestOptions, Response, Result, Start, TransformDefinition,
    TransformFileArgs, TransformOperation, TransformPlan, TransformPurpose, TransformRequestArgs,
    TransformValidateArgs, TransformVariantArgs, TransformedFile, TransformedRequest,
    TransformedVariant, Update, UpdateById, Upload, UploadTransformer, Value, document, group,
    handle, json, register_upload_variants, start_with, text,
};
use http::{Request, StatusCode};

#[derive(Clone)]
struct Log<T>(Arc<Mutex<Vec<T>>>);

impl<T> Log<T> {
    fn new() -> Self {
        Self(Arc::default())
    }

    fn add(&self, entry: T) {
        self.0.lock().unwrap().push(entry);
    }

    fn take(&self) -> Vec<T> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

struct Media {
    cms: Cms,
    directory: PathBuf,
}

impl Drop for Media {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

impl Media {
    async fn new(name: &str, transformers: impl IntoIterator<Item = UploadTransformer>) -> Self {
        Self::with(name, |media| media, transformers).await
    }

    async fn with(
        name: &str,
        change: impl FnOnce(Collection) -> Collection,
        transformers: impl IntoIterator<Item = UploadTransformer>,
    ) -> Self {
        let directory = env::temp_dir().join(format!("transformers_{name}_{}", process::id()));
        let collection = Collection::new("media")
            .authorship(false)
            .upload(Upload::new().static_dir(directory.to_str().unwrap()))
            .field(text("alt"))
            .field(group("details").field(text("caption").required()));
        let mut config = Config::new("secret", Memory).collection(change(collection));
        config.settings.upload.transformers.extend(transformers);
        let cms = start_with(config, Start::Command).await.unwrap();
        Self { cms, directory }
    }

    async fn create(&self, data: Document, file: File) -> Result<Document> {
        let mut all = document! { "alt": "note", "details": { "caption": "A note" } };
        all.extend(data);
        let args = Create::new("media", all).file(file).override_access(true);
        self.cms.create(args).await
    }

    async fn update(&self, doc: &Document, data: Document, file: Option<File>) -> Result<Document> {
        let mut args = UpdateById::new("media", doc.id().unwrap(), data).override_access(true);
        args.file = file;
        self.cms.update_by_id(args).await
    }

    async fn count(&self) -> i64 {
        let args = Count::new("media").override_access(true);
        self.cms.count(args).await.unwrap().total_docs
    }

    fn read(&self, doc: &Document, path: &str) -> String {
        let name = doc.at(path).and_then(Value::as_str).unwrap();
        fs::read_to_string(self.directory.join(name)).unwrap()
    }

    fn read_bytes(&self, name: &str) -> Vec<u8> {
        fs::read(self.directory.join(name)).unwrap()
    }

    async fn get(&self, path: &str, headers: &[(&str, &str)]) -> (StatusCode, String) {
        let mut request = Request::get(format!("/api/media/file/{path}"));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = handle(&self.cms, request.body(Body::Empty).unwrap()).await;
        let (head, body) = response.into_parts();
        let body = body.collect(usize::MAX).await.unwrap();
        (head.status, String::from_utf8_lossy(&body).into_owned())
    }
}

fn file(name: &str, mime_type: &str, data: impl Into<Bytes>) -> File {
    let data = data.into();
    File {
        name: name.into(),
        mimetype: mime_type.into(),
        size: data.len() as u64,
        data,
        ..File::default()
    }
}

fn note(text: &str) -> File {
    file("note.md", "text/markdown", text.to_owned())
}

fn png(name: &str, side: u32, extra: &str) -> File {
    let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    data.extend([side.to_be_bytes(), side.to_be_bytes()].concat());
    data.extend(b"\x08\x06\0\0\0");
    data.extend(extra.bytes());
    file(name, "image/png", data)
}

fn video(name: &str) -> File {
    file(
        name,
        "video/mp4",
        &b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom\0\0\0\x08mdat"[..],
    )
}

fn stage(slug: &str) -> UploadTransformer {
    UploadTransformer::new(slug).mime_types(["text/markdown"])
}

fn writes(transforms: Value) -> TransformedFile {
    TransformedFile {
        transforms: Some(transforms),
        ..TransformedFile::default()
    }
}

fn gives(file: File) -> TransformedFile {
    TransformedFile {
        file: Some(file),
        ..TransformedFile::default()
    }
}

fn claims(keys: &[&str]) -> TransformPlan {
    TransformPlan {
        can_transform: true,
        handled_transform_keys: keys.iter().map(|key| (*key).into()).collect(),
        options: None,
    }
}

fn error_paths(error: &Error) -> Vec<String> {
    let errors = error
        .data
        .as_ref()
        .and_then(|data| data["errors"].as_array());
    let paths = errors.into_iter().flatten().map(|error| &error["path"]);
    paths
        .filter_map(|path| Some(path.as_str()?.into()))
        .collect()
}

fn watermark(calls: &Log<TransformValidateArgs>) -> TransformDefinition {
    let calls = calls.clone();
    let schema = json!({
        "type": "object",
        "properties": { "text": { "type": "string", "minLength": 1 } },
        "required": ["text"],
    });
    TransformDefinition::new("watermark", schema).validate(move |args: TransformValidateArgs| {
        let is_allowed = args.value["text"] != "forbidden";
        calls.add(args);
        (!is_allowed).then(|| "watermark: this text is not allowed".to_owned())
    })
}

#[tokio::test]
async fn stages_get_the_document_with_the_new_file() {
    let docs = Log::new();
    let (planned, run) = (docs.clone(), docs.clone());
    let recorder = stage("recorder")
        .can_transform(move |args: CanTransformArgs| {
            planned.add(args.doc);
            true
        })
        .transform_file(move |args: TransformFileArgs| {
            assert_eq!(args.doc, args.original_doc);
            run.add(args.doc);
            TransformedFile::default()
        });
    let media = Media::new("document", [recorder]).await;
    let created = media.create(Document::new(), note("hello")).await.unwrap();
    let data = document! { "alt": "changed" };
    let new = Some(note("replacement"));
    media.update(&created, data, new).await.unwrap();
    let docs = docs.take();
    for (doc, alt, size) in [
        (&docs[0], "note", 5),
        (&docs[1], "note", 5),
        (&docs[2], "changed", 11),
        (&docs[3], "changed", 11),
    ] {
        assert_eq!(doc.text("alt"), Some(alt));
        assert_eq!(doc.at("details.caption"), Some(&json!("A note")));
        assert_eq!(doc.get("filesize"), Some(&json!(size)));
        assert_eq!(doc.text("filename"), Some("note.md"));
        assert_eq!(doc.text("mimeType"), Some("text/markdown"));
    }
    assert_eq!(docs.len(), 4);
}

#[tokio::test]
async fn a_stage_can_set_transforms() {
    let hooks = Log::new();
    let (validated, changed) = (hooks.clone(), hooks.clone());
    let next = Arc::new(Mutex::new(json!({ "score": 1 })));
    let written = next.clone();
    let setter = stage("setter")
        .transform_file(move |_: TransformFileArgs| writes(written.lock().unwrap().clone()));
    let change = |media: Collection| {
        media
            .before_validate(move |args: BeforeValidateArgs| {
                validated.add(("validate", args.data.get("_transforms").cloned()));
            })
            .before_change(move |args: BeforeChangeArgs| {
                changed.add(("change", args.data.get("_transforms").cloned()));
            })
    };
    let media = Media::with("set", change, [setter]).await;
    let first = media.create(Document::new(), note("one")).await.unwrap();
    let second = media.create(Document::new(), note("two")).await.unwrap();
    let score = json!({ "score": 1 });
    assert_eq!(first.get("_transforms"), Some(&score));
    let seen = hooks.take();
    let expected = ["validate", "change"].map(|hook| (hook, Some(score.clone())));
    assert_eq!(seen[..2], expected);

    let by_id = media.update(&first, Document::new(), Some(note("new")));
    let by_id = by_id.await.unwrap();
    let args = Update::new("media", Document::new())
        .filter(json!({ "id": { "equals": second.id().unwrap() } }))
        .file(note("new"))
        .override_access(true);
    let bulk = media.cms.update(args).await.unwrap();
    assert!(bulk.errors.is_empty());
    assert_eq!(bulk.docs[0].get("_transforms"), by_id.get("_transforms"));
    assert_eq!(by_id.get("_transforms"), Some(&score));

    *next.lock().unwrap() = json!({ "focalPoint": { "x": 20.4, "y": 80 } });
    let doc = media.create(Document::new(), note("three")).await.unwrap();
    assert_eq!(doc.get("focalX"), Some(&json!(20)));
    assert_eq!(doc.get("focalY"), Some(&json!(80)));
}

#[tokio::test]
async fn wrong_transforms_of_a_stage_change_nothing() {
    let next = Arc::new(Mutex::new(Value::Null));
    let written = next.clone();
    let setter = stage("setter")
        .transform_file(move |_: TransformFileArgs| writes(written.lock().unwrap().clone()));
    let media = Media::new("wrong", [setter]).await;
    let doc = media.create(Document::new(), note("hello")).await.unwrap();
    for (transforms, draft) in [
        (json!({ "crop": "not-a-crop" }), false),
        (json!({ "crop": "not-a-crop" }), true),
    ] {
        *next.lock().unwrap() = transforms;
        let args = UpdateById::new("media", doc.id().unwrap(), Document::new())
            .file(note("replacement"))
            .draft(draft)
            .override_access(true);
        let error = media.cms.update_by_id(args).await.unwrap_err();
        assert_eq!(error.name, "TransformerContractError");
        assert!(
            error
                .message
                .starts_with("The \"setter\" transformer wrote")
        );
        assert_eq!(media.read(&doc, "filename"), "hello");
        assert_eq!(fs::read_dir(&media.directory).unwrap().count(), 1);
    }

    let crop = json!({ "x": 0, "y": 0, "width": 1, "height": 1 });
    *next.lock().unwrap() = json!({ "crop": crop });
    let created = media.create(Document::new(), note("second")).await;
    assert_eq!(error_paths(&created.unwrap_err()), ["_transforms.crop"]);
    assert_eq!(media.count().await, 1);
}

#[tokio::test]
async fn a_changed_key_starts_again_from_the_original() {
    let types = Log::new();
    let seen = types.clone();
    let suffix = stage("suffix")
        .can_transform(|_| claims(&["suffix"]))
        .transform_file(move |args: TransformFileArgs| {
            seen.add(args.source.mime_type.clone());
            async move {
                let original = args.original_source.read(None).await?;
                let suffix = args.doc.at("_transforms.suffix").and_then(Value::as_str);
                let text = String::from_utf8_lossy(&original) + suffix.unwrap_or_default();
                Ok::<_, Error>(gives(note(&text)))
            }
        });
    let media = Media::new("rebuild", [suffix]).await;
    let transforms = document! { "_transforms": { "suffix": "!" } };
    let created = media.create(transforms, note("hello")).await.unwrap();
    assert_eq!(media.read(&created, "filename"), "hello!");
    types.take();
    let transforms = document! { "_transforms": { "suffix": "?" } };
    let updated = media.update(&created, transforms, None).await.unwrap();
    assert_eq!(types.take(), ["text/markdown"]);
    assert_eq!(updated.text("mimeType"), Some("text/markdown"));
    assert_eq!(media.read(&updated, "filename"), "hello?");
    assert_eq!(media.read(&updated, "original.filename"), "hello");
}

#[tokio::test]
async fn the_result_of_a_stage_names_the_file() {
    let result = Arc::new(Mutex::new(File::default()));
    let given = result.clone();
    let stage = UploadTransformer::new("replace")
        .mime_types(["application/json"])
        .transform_file(move |_: TransformFileArgs| TransformedFile {
            file: Some(given.lock().unwrap().clone()),
            is_complete: true,
            transforms: None,
        });
    let media = Media::new("names", [stage]).await;
    let mut image = png("data.json", 3, "");
    image.mimetype = "application/json".into();
    for (output, name, mime_type) in [
        (
            file("report.csv", "text/csv", "a\n1\n"),
            "report.csv",
            "text/csv",
        ),
        (image, "data.png", "image/png"),
        (file("", "", "{\"a\":2}"), "data.json", "application/json"),
    ] {
        *result.lock().unwrap() = output;
        let source = file("data.json", "application/json", "{\"a\":1}");
        let doc = media.create(Document::new(), source).await.unwrap();
        assert_eq!(doc.text("filename"), Some(name));
        assert_eq!(doc.text("mimeType"), Some(mime_type));
        let args = DeleteById::new("media", doc.id().unwrap()).override_access(true);
        media.cms.delete_by_id(args).await.unwrap();
    }
}

#[tokio::test]
async fn declared_keys_are_checked_whenever_they_are_given() {
    let calls = Log::new();
    let transforms = Arc::new(Mutex::new(None));
    let next = transforms.clone();
    let checker = stage("checker")
        .can_transform(|_| claims(&["watermark"]))
        .transform_definitions([watermark(&calls)])
        .transform_file(move |_: TransformFileArgs| TransformedFile {
            transforms: next.lock().unwrap().clone(),
            ..TransformedFile::default()
        });
    let media = Media::new("declared", [checker]).await;
    let given = |text: &str| document! { "_transforms": { "watermark": { "text": text } } };
    let created = media.create(given("draft"), note("hello")).await.unwrap();
    let [call] = calls.take().try_into().unwrap();
    assert_eq!(call.collection_slug, "media");
    assert_eq!(call.value, json!({ "text": "draft" }));
    assert_eq!(call.transforms.get("watermark"), Some(&call.value));
    assert_eq!(call.doc.text("alt"), Some("note"));
    assert_eq!(call.doc.text("filename"), Some("note.md"));
    assert_eq!(call.doc.text("mimeType"), Some("text/markdown"));
    assert_eq!(call.doc.get("filesize"), Some(&json!(5)));
    let kept = call.original_doc.at("_transforms.watermark");
    assert_eq!(kept, Some(&call.value));

    let data = document! { "alt": "changed" };
    media.update(&created, data, None).await.unwrap();
    assert_eq!(calls.take().len(), 0);
    let update = media.update(&created, given("draft"), Some(note("hello world")));
    update.await.unwrap();
    let [call] = calls.take().try_into().unwrap();
    assert_eq!(call.doc.get("filesize"), Some(&json!(11)));

    *transforms.lock().unwrap() = Some(json!({ "watermark": { "text": "forbidden" } }));
    let error = media.create(Document::new(), note("second")).await;
    assert_eq!(error_paths(&error.unwrap_err()), ["_transforms.watermark"]);
    assert_eq!(media.count().await, 1);
}

fn owner(
    slug: &'static str,
    mime_type: &str,
    variants: &'static [(&'static str, Option<&'static [&'static str]>)],
) -> UploadTransformer {
    UploadTransformer::new(slug)
        .mime_types([mime_type])
        .init(move |config: Config| {
            let sizes = variants.iter().map(|(name, keys)| match keys {
                Some(keys) => {
                    let keys = keys.iter().map(|key| (*key).to_owned());
                    ImageSize::new(*name).uses_transform_keys(keys.collect::<Vec<_>>())
                }
                None => ImageSize::new(*name),
            });
            register_upload_variants(config, slug, [("media", sizes.collect())])
        })
}

type Run = (Option<String>, String, Option<Value>);

fn record(runs: &Log<Run>) -> impl Fn(TransformFileArgs) -> TransformedFile + use<> {
    let runs = runs.clone();
    move |args: TransformFileArgs| {
        runs.add((args.variant_name, args.source.mime_type, args.options));
        TransformedFile::default()
    }
}

fn with_type(args: CanTransformArgs) -> TransformPlan {
    TransformPlan {
        can_transform: true,
        options: Some(args.mime_type.into()),
        ..TransformPlan::default()
    }
}

#[tokio::test]
async fn stages_run_on_each_variant() {
    let (runs, asked, options) = (Log::new(), Log::new(), Log::new());
    let (names, given) = (asked.clone(), options.clone());
    let poster = owner("poster", "video/mp4", &[("front", None), ("back", None)])
        .can_transform(move |args: CanTransformArgs| {
            names.add(args.variant_name);
            TransformPlan {
                can_transform: true,
                options: Some(json!({ "frame": 1 })),
                ..TransformPlan::default()
            }
        })
        .transform_file(|_: TransformFileArgs| TransformedFile::default())
        .transform_variant(move |args: TransformVariantArgs| {
            given.add(args.options);
            TransformedVariant::from(png("frame.png", 16, &args.variant_name))
        });
    let images = UploadTransformer::new("images")
        .mime_types(["image/png"])
        .can_transform(with_type)
        .transform_file(record(&runs));
    let videos = UploadTransformer::new("videos")
        .mime_types(["video/mp4"])
        .can_transform(with_type)
        .transform_file(record(&runs));
    let media = Media::new("variants", [images, videos, poster]).await;
    let doc = media.create(Document::new(), video("a.mp4")).await.unwrap();
    assert_eq!(asked.take(), [None]);
    assert_eq!(options.take(), vec![Some(json!({ "frame": 1 })); 2]);
    let run = |variant: Option<&str>, mime_type: &str| {
        let options = Some(json!(mime_type));
        (variant.map(str::to_owned), mime_type.to_owned(), options)
    };
    let expected = [
        run(None, "video/mp4"),
        run(Some("front"), "image/png"),
        run(Some("back"), "image/png"),
    ];
    let mut found = runs.take();
    found[1..].sort_by_key(|run| run.0.as_deref() != Some("front"));
    assert_eq!(found, expected);
    for (name, file) in [("front", "a-16x16.png"), ("back", "a-16x16-1.png")] {
        let entry = doc.at(&format!("variants.{name}")).unwrap();
        assert_eq!(entry["filename"], file);
        assert_eq!(entry["width"], 16);
        assert!(media.read_bytes(file).ends_with(name.as_bytes()));
    }
}

#[tokio::test]
async fn variants_are_made_from_the_changed_file_and_the_original() {
    let read = Log::new();
    let seen = read.clone();
    let cover = owner("cover", "text/markdown", &[("cover", None)]).transform_variant(
        move |args: TransformVariantArgs| {
            let seen = seen.clone();
            async move {
                let source = args.source.read(None).await?;
                let original = args.original_source.read(None).await?;
                seen.add((source, original.clone()));
                Ok::<_, Error>(TransformedVariant::from(file(
                    "cover.md",
                    "text/markdown",
                    original,
                )))
            }
        },
    );
    let stamp = stage("stamp").transform_file(async |args: TransformFileArgs| {
        let source = args.source.read(None).await?;
        let text = String::from_utf8_lossy(&source) + "!";
        Ok::<_, Error>(gives(note(&text)))
    });
    let media = Media::new("stamp", [cover, stamp]).await;
    let doc = media.create(Document::new(), note("hello")).await.unwrap();
    assert_eq!(read.take(), [(Bytes::from("hello!"), Bytes::from("hello"))]);
    assert_eq!(media.read(&doc, "filename"), "hello!");
    assert_eq!(media.read(&doc, "variants.cover.filename"), "hello!");
}

#[tokio::test]
async fn a_variant_run_must_not_change_the_document() {
    let image = |_: TransformVariantArgs| TransformedVariant::from(png("frame.png", 16, ""));
    let poster = owner("poster", "video/mp4", &[("poster", None)]).transform_variant(image);
    let setter = UploadTransformer::new("setter")
        .mime_types(["image/png", "video/mp4"])
        .transform_file(|args: TransformFileArgs| {
            let score = args.doc.at("_transforms.score").cloned();
            match args.variant_name {
                Some(_) if score == Some(json!(1)) => TransformedFile::default(),
                Some(_) => writes(json!({ "score": 2 })),
                None if args.doc.text("alt") == Some("wrong") => TransformedFile::default(),
                None => writes(json!({ "score": 1 })),
            }
        });
    let media = Media::new("frozen", [poster, setter]).await;
    let doc = media.create(Document::new(), video("a.mp4")).await.unwrap();
    assert_eq!(doc.get("_transforms"), Some(&json!({ "score": 1 })));
    let wrong = document! { "alt": "wrong" };
    media.create(wrong, video("b.mp4")).await.unwrap_err();
    assert_eq!(media.count().await, 1);
}

#[tokio::test]
async fn only_variants_that_use_a_changed_key_are_made_again() {
    let made = Log::new();
    let seen = made.clone();
    let poster = owner(
        "poster",
        "image/png",
        &[
            ("plain", None),
            ("square", Some(&["focalPoint"])),
            ("fixed", Some(&[])),
        ],
    )
    .can_transform(|_| claims(&["crop"]))
    .transform_file(|_: TransformFileArgs| TransformedFile::default())
    .transform_variant(move |args: TransformVariantArgs| {
        let point = args.doc.at("_transforms.focalPoint").cloned();
        let point = point.map(|point| point.to_string());
        seen.add(args.variant_name);
        TransformedVariant::from(png("frame.png", 16, &point.unwrap_or_default()))
    });
    let media = Media::new("keep", [poster]).await;
    let image = png("a.png", 100, "");
    let created = media.create(Document::new(), image).await.unwrap();
    let mut names = made.take();
    names.sort();
    assert_eq!(names, ["fixed", "plain", "square"]);

    let crop = json!({ "x": 0, "y": 0, "width": 50, "height": 50 });
    let transforms = document! { "_transforms": { "crop": crop } };
    let cropped = media.update(&created, transforms, None).await.unwrap();
    assert_eq!(made.take(), ["plain"]);
    for name in ["fixed", "square"] {
        let path = format!("variants.{name}");
        assert_eq!(cropped.at(&path), created.at(&path));
    }

    let point = json!({ "x": 20, "y": 30 });
    let transforms = document! { "_transforms": { "crop": crop, "focalPoint": point } };
    let updated = media.update(&cropped, transforms, None).await.unwrap();
    let mut names = made.take();
    names.sort();
    assert_eq!(names, ["plain", "square"]);
    let square = updated.at("variants.square.filename").unwrap();
    let square = media.read_bytes(square.as_str().unwrap());
    assert!(square.ends_with(br#"{"x":20,"y":30}"#));
    assert_eq!(updated.at("variants.fixed"), created.at("variants.fixed"));
    let original = "original.filename";
    assert_eq!(updated.at(original), created.at(original));
}

#[tokio::test]
async fn a_variant_without_keys_stays_when_only_the_focal_point_changes() {
    let made = Log::new();
    let seen = made.clone();
    let poster = owner("poster", "image/png", &[("plain", None)]).transform_variant(
        move |args: TransformVariantArgs| {
            seen.add(args.variant_name);
            TransformedVariant::from(png("frame.png", 16, ""))
        },
    );
    let media = Media::new("plain", [poster]).await;
    let image = png("a.png", 100, "");
    let created = media.create(Document::new(), image).await.unwrap();
    let transforms = document! { "_transforms": { "focalPoint": { "x": 20, "y": 30 } } };
    let updated = media.update(&created, transforms, None).await.unwrap();
    assert_eq!(made.take(), ["plain"]);
    let path = "variants.plain.filename";
    assert_eq!(updated.at(path), created.at(path));
    assert_eq!(updated.get("focalX"), Some(&json!(20)));
}

#[tokio::test]
async fn a_key_of_a_later_stage_makes_the_variant_again() {
    for is_claimed_for_variants_only in [false, true] {
        let runs = Log::new();
        let seen = runs.clone();
        let poster = owner("poster", "video/mp4", &[("poster", Some(&[]))]).transform_variant(
            |_: TransformVariantArgs| TransformedVariant::from(png("frame.png", 16, "")),
        );
        let marker = UploadTransformer::new("marker")
            .mime_types(["image/png", "video/mp4"])
            .can_transform(move |args: CanTransformArgs| {
                match args.variant_name.is_none() && is_claimed_for_variants_only {
                    true => true.into(),
                    false => claims(&["tint"]),
                }
            })
            .transform_file(move |args: TransformFileArgs| {
                let tint = args.doc.at("_transforms.tint").cloned();
                seen.add((args.variant_name, tint.unwrap()));
                TransformedFile::default()
            });
        let name = format!("later_{is_claimed_for_variants_only}");
        let media = Media::new(&name, [poster, marker]).await;
        let transforms = document! { "_transforms": { "tint": "red" } };
        let created = media.create(transforms, video("a.mp4")).await.unwrap();
        runs.take();
        let transforms = document! { "_transforms": { "tint": "blue" } };
        let updated = media.update(&created, transforms, None).await.unwrap();
        let expected = [None, Some("poster".to_owned())].map(|name| (name, json!("blue")));
        assert_eq!(runs.take(), expected);
        let path = "variants.poster.filename";
        assert_ne!(updated.at(path), created.at(path));
    }
}

#[tokio::test]
async fn a_failing_variant_fails_the_upload() {
    let poster = owner("poster", "video/mp4", &[("poster", None)]).transform_variant(
        |_: TransformVariantArgs| -> Result<TransformedVariant> {
            Err(Error::internal("poster: cannot read this video"))
        },
    );
    let media = Media::new("fail", [poster]).await;
    let error = media.create(Document::new(), video("a.mp4")).await;
    let error = error.unwrap_err();
    assert_eq!(error.name, "FileUploadError");
    assert_eq!(error.status, StatusCode::BAD_REQUEST);
    assert_eq!(media.count().await, 0);
}

fn answer(status: StatusCode, body: impl Into<Body>) -> Response {
    let mut response = Response::new(body.into());
    *response.status_mut() = status;
    response
}

fn asks(name: &'static str) -> impl Fn(CanTransformArgs) -> bool {
    move |args: CanTransformArgs| args.req.query.contains_key(name)
}

fn finishes(response: Response) -> TransformedRequest {
    TransformedRequest {
        is_complete: false,
        response: Some(response),
    }
}

#[tokio::test]
async fn requests_run_through_the_stages() {
    let calls = Log::new();
    let count = |name: &'static str| {
        let calls = calls.clone();
        move || calls.add(name)
    };
    let (nothing, redirects, fails, reads, forgets) = (
        count("nothing"),
        count("redirect"),
        count("fails"),
        count("reads"),
        count("forgets"),
    );
    let transformers = [
        stage("suffix")
            .can_transform(asks("suffix"))
            .handle_request(async |args: TransformRequestArgs| {
                let source = args.source_file.call(()).await?.into_body();
                let source = source.collect(usize::MAX).await?;
                let text = String::from_utf8_lossy(&source) + "-suffix";
                Ok::<_, Error>(finishes(answer(StatusCode::OK, text.into_owned())))
            }),
        stage("nothing")
            .can_transform(asks("nothing"))
            .handle_request(move |_: TransformRequestArgs| {
                nothing();
                TransformedRequest::default()
            }),
        stage("redirect")
            .can_transform(asks("redirect"))
            .handle_request(move |_: TransformRequestArgs| {
                redirects();
                finishes(answer(StatusCode::FOUND, Body::Empty))
            }),
        stage("fails").can_transform(asks("fails")).handle_request(
            move |_: TransformRequestArgs| -> Result<TransformedRequest> {
                fails();
                Err(Error::internal("This stage fails."))
            },
        ),
        stage("reads").can_transform(asks("reads")).handle_request(
            move |args: TransformRequestArgs| {
                reads();
                async move {
                    args.source_file.call(()).await?;
                    Err::<TransformedRequest, _>(Error::internal("This stage fails."))
                }
            },
        ),
        stage("forgets")
            .can_transform(asks("forgets"))
            .handle_request(move |args: TransformRequestArgs| {
                forgets();
                async move {
                    args.source_file.call(()).await?;
                    Ok::<_, Error>(TransformedRequest::default())
                }
            }),
    ];
    let change = |media: Collection| media.read_access(|_: AccessArgs| true);
    let media = Media::with("requests", change, transformers).await;
    media.create(Document::new(), note("hello")).await.unwrap();
    for (query, status, body, expected) in [
        ("", 200, Some("hello"), None),
        (
            "?suffix=1&nothing=1",
            200,
            Some("hello-suffix"),
            Some("nothing"),
        ),
        ("?redirect=1", 302, Some(""), Some("redirect")),
        ("?fails=1", 500, None, Some("fails")),
        ("?reads=1", 500, None, Some("reads")),
        ("?forgets=1", 500, None, Some("forgets")),
    ] {
        let (found, text) = media.get(&format!("note.md{query}"), &[]).await;
        assert_eq!(found, status, "{query}");
        if let Some(body) = body {
            assert_eq!(text, body);
        }
        assert_eq!(calls.take().pop(), expected, "{query}");
    }
}

#[tokio::test]
async fn reading_and_transforming_a_file_are_checked_apart() {
    let events = Log::new();
    let (access, asked) = (events.clone(), events.clone());
    let suffix = stage("suffix")
        .can_transform(move |args: CanTransformArgs| {
            let is_asked = args.req.query.contains_key("suffix");
            if is_asked {
                asked.add("canTransform");
            }
            is_asked
        })
        .handle_request(|_: TransformRequestArgs| finishes(answer(StatusCode::OK, "changed")));
    let change = |media: Collection| {
        media.read_access(move |args: AccessArgs| {
            let mode = match args.req.is_file_transform {
                true => "transform",
                false => "plain",
            };
            access.add(mode);
            !args.req.headers.contains_key(format!("x-deny-{mode}"))
        })
    };
    let media = Media::with("access", change, [suffix]).await;
    media.create(Document::new(), note("hello")).await.unwrap();
    let plain = file("plain.txt", "text/plain", "plain");
    media.create(Document::new(), plain).await.unwrap();
    events.take();
    let (no_plain, no_transform) = (("x-deny-plain", "true"), ("x-deny-transform", "true"));
    for (path, denied, seen, body) in [
        (
            "note.md?suffix=1",
            &[no_plain, no_transform][..],
            &["transform", "plain"][..],
            None,
        ),
        (
            "note.md?suffix=1",
            &[no_plain],
            &["transform", "canTransform"],
            Some("changed"),
        ),
        ("note.md", &[no_transform], &["plain"], Some("hello")),
        ("note.md", &[no_plain], &["plain"], None),
        (
            "plain.txt?suffix=1",
            &[no_transform],
            &["plain"],
            Some("plain"),
        ),
    ] {
        let (status, text) = media.get(path, denied).await;
        let expected = body.map_or(StatusCode::FORBIDDEN, |_| StatusCode::OK);
        assert_eq!(status, expected, "{path}");
        if let Some(body) = body {
            assert_eq!(text, body);
        }
        assert_eq!(events.take(), seen, "{path}");
    }
}

#[tokio::test]
async fn saved_transforms_are_applied_before_those_of_the_request() {
    let calls = Log::new();
    let seen = calls.clone();
    let stage = stage("late")
        .can_transform(|args: CanTransformArgs| {
            let is_request = args.operation == TransformOperation::Request;
            let purpose = match args.purpose {
                Some(TransformPurpose::PersistedDefault) => "saved",
                _ => "asked",
            };
            TransformPlan {
                can_transform: is_request,
                handled_transform_keys: vec!["crop".into()],
                options: Some(purpose.into()),
            }
        })
        .handle_request(move |args: TransformRequestArgs| {
            seen.add(args.options.unwrap());
            async move { Ok::<_, Error>(finishes(args.source_file.call(()).await?)) }
        });
    let change = |media: Collection| media.read_access(|_: AccessArgs| true);
    let images = stage.mime_types(["image/png"]);
    let media = Media::with("phases", change, [images]).await;
    let crop = json!({ "x": 0, "y": 0, "width": 10, "height": 10 });
    let transforms = document! { "_transforms": { "crop": crop } };
    let image = png("a.png", 100, "");
    let doc = media.create(transforms, image.clone()).await.unwrap();
    assert_eq!(doc.get("_stored"), Some(&json!(false)));
    let name = doc.text("filename").unwrap();
    media.get(name, &[]).await;
    assert_eq!(calls.take(), ["saved", "asked"]);

    let image = File {
        name: "b.png".into(),
        ..image
    };
    let doc = media.create(Document::new(), image).await.unwrap();
    let name = doc.text("filename").unwrap();
    media.get(&format!("{name}?grey=1"), &[]).await;
    assert_eq!(calls.take(), ["asked"]);
}

#[tokio::test]
async fn only_the_owner_of_a_requested_variant_builds_it() {
    let calls = Log::new();
    let transformer = |slug: &'static str, variants, also_saved: bool| {
        let calls = calls.clone();
        owner(slug, "application/pdf", variants)
            .can_transform(move |args: CanTransformArgs| match args.purpose {
                Some(TransformPurpose::PersistedDefault) if also_saved => claims(&["focalPoint"]),
                purpose => (purpose == Some(TransformPurpose::PersistedDefault)).into(),
            })
            .handle_request(move |args: TransformRequestArgs| {
                calls.add((slug, args.variant_name.clone().unwrap()));
                async move { Ok::<_, Error>(finishes(args.source_file.call(()).await?)) }
            })
    };
    let pdf = || file("a.pdf", "application/pdf", "%PDF-1.4 text");
    let change = |media: Collection| media.read_access(|_: AccessArgs| true);
    for (name, also_saved) in [("owner", false), ("owners", true)] {
        let transformers = [
            transformer("preview", &[("preview", None)], false),
            transformer("cover", &[("cover", None)], also_saved),
        ];
        let media = Media::with(name, change, transformers).await;
        let doc = media.create(Document::new(), pdf()).await.unwrap();
        let preview = doc.at("variants.preview").unwrap();
        assert_eq!(preview["_stored"], false);
        let (status, _) = media.get(preview["filename"].as_str().unwrap(), &[]).await;
        assert_eq!(status, StatusCode::OK);
        let mut expected = vec![("preview", "preview".to_owned())];
        if also_saved {
            expected.push(("cover", "preview".to_owned()));
        }
        assert_eq!(calls.take(), expected);
    }
}

#[tokio::test]
async fn an_edit_has_to_be_a_number() {
    let editor = UploadTransformer::new("editor")
        .mime_types(["image/png"])
        .can_transform(|_: CanTransformArgs| claims(&["crop"]))
        .transform_file(|_| TransformedFile::default());
    let change = |media: Collection| media.drafts(true);
    let media = Media::with("numbers", change, [editor]).await;
    let crop = document! { "uploadEdits": {
        "crop": { "height": "10", "unit": "%", "width": "10", "x": "-5", "y": "x" },
    } };
    let req = media.cms.request(RequestOptions::default());
    let req = req.with(|parts| parts.query = Arc::new(crop));
    let message = "crop.height: Invalid input: expected number, received NaN, \
                   crop.x: Too small: expected number to be >=0, \
                   crop.y: Invalid input: expected number, received NaN";
    let check = |error: Error, id: Value| {
        assert_eq!(error.message, "The following field is invalid: Transforms");
        assert_eq!(error_paths(&error), ["_transforms"]);
        let data = error.data.as_ref().unwrap();
        assert_eq!(data["errors"][0]["message"], message);
        assert_eq!(data.get("id").cloned().unwrap_or_default(), id);
    };

    let data = document! { "details": { "caption": "A note" } };
    let mut args = Create::new("media", data).file(png("a.png", 100, ""));
    args.override_access = true;
    args.request.req = Some(req.clone());
    check(media.cms.create(args).await.unwrap_err(), Value::Null);

    let doc = media.create(Document::new(), png("a.png", 100, ""));
    let id = doc.await.unwrap().id().unwrap();
    let mut args = UpdateById::new("media", id.clone(), Document::new());
    args.override_access = true;
    args.request.req = Some(req);
    let update = || media.cms.update_by_id(args.clone());
    check(update().await.unwrap_err(), id.clone().into());

    let mut draft = args.clone();
    draft.draft = true;
    let draft = media.cms.update_by_id(draft).await.unwrap();
    assert_eq!(draft.at("_transforms.crop.y"), Some(&Value::Null));
    check(update().await.unwrap_err(), id.into());
}

#[tokio::test]
async fn a_copy_without_a_focal_point_gets_the_centre() {
    let media = Media::new("centre", []).await;
    let svg = file(
        "a.svg",
        "image/svg+xml",
        "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    );
    let doc = media.create(Document::new(), svg).await.unwrap();
    let doc = media.update(&doc, Document::new(), Some(png("b.png", 9, "")));
    let doc = doc.await.unwrap();
    assert!(doc.get("focalX").is_none_or(Value::is_null));
    let copy = Duplicate::new("media", doc.id().unwrap()).override_access(true);
    let copy = media.cms.duplicate(copy).await.unwrap();
    assert_eq!((&copy["focalX"], &copy["focalY"]), (&50.into(), &50.into()));
}

#[tokio::test]
async fn addresses_start_with_the_base_path() {
    let directory = env::temp_dir().join(format!("transformers_base_{}", process::id()));
    let upload = Upload::new().static_dir(directory.to_str().unwrap());
    let media = Collection::new("media").read_access(|_: AccessArgs| true);
    let mut config = Config::new("secret", Memory)
        .collection(media.upload(upload))
        .server_url("http://localhost:3000/ignored");
    config.settings.base_path = "/cms/".into();
    let cms = start_with(config, Start::Command).await.unwrap();
    let media = Media { cms, directory };
    let doc = media.create(Document::new(), png("a b.png", 9, "")).await;
    let doc = doc.unwrap();
    let url = "http://localhost:3000/cms/api/media/file/a%20b.png";
    assert_eq!(
        (&doc["url"], &doc["original"]["url"]),
        (&url.into(), &url.into())
    );
    let request = Request::get("/cms/api/media/file/a%20b.png");
    let response = handle(&media.cms, request.body(Body::Empty).unwrap()).await;
    assert_eq!(response.status(), StatusCode::OK);
}
