use std::{
    env, fs,
    path::PathBuf,
    process,
    sync::{Arc, Mutex},
};

use bytes::Bytes;
use cargohold::{
    AfterErrorArgs, AfterErrorResult, Body, Cms, Collection, Config, Create, Document, DocumentExt,
    File, ImageSize, LocalApi, Memory, RequestOptions, Result, SharpCollection, Start, UpdateById,
    Upload, Value, db, document, handle, json, sharp_transformer, start_with,
};
use http::{Request, StatusCode};
use image::{
    Delay, Frame, Rgba, RgbaImage,
    codecs::gif::{GifEncoder, Repeat},
};
use pictures::{corners, turned};

mod pictures;

const TURNS: std::ops::RangeInclusive<u8> = 1..=8;
const ALL: [&str; 4] = ["red", "green", "blue", "yellow"];
const HALF: [u32; 4] = [30, 0, 30, 40];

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
    async fn new(name: &str, sizes: SharpCollection) -> Self {
        Self::with(name, sizes, |config| config).await
    }

    async fn with(
        name: &str,
        sizes: SharpCollection,
        change: impl FnOnce(Config) -> Config,
    ) -> Self {
        let directory = env::temp_dir().join(format!("turned_{name}_{}", process::id()));
        let upload = Upload::new().static_dir(directory.to_str().unwrap());
        let media = Collection::new("media")
            .upload(upload)
            .create_access(|_| true);
        let mut config = change(Config::new("secret", Memory).collection(media));
        let sharp = sharp_transformer().collection("media", sizes);
        config.settings.upload.transformers.push(sharp.into());
        let cms = start_with(config, Start::Command).await.unwrap();
        Self { cms, directory }
    }

    async fn create(&self, name: &str, data: Bytes) -> Result<Document> {
        let args = Create::new("media", Document::new()).file(file(name, data));
        self.cms.create(args.override_access(true)).await
    }

    async fn crop(&self, doc: &Document, [x, y, width, height]: [u32; 4]) -> Result<Document> {
        let percent = |part: u32, whole: u32| f64::from(part) / f64::from(whole) * 100.0;
        let edits = document! { "uploadEdits": {
            "crop": {
                "height": percent(height, 80),
                "unit": "%",
                "width": percent(width, 60),
                "x": percent(x, 60),
                "y": percent(y, 80),
            },
            "heightInPixels": height,
            "widthInPixels": width,
        } };
        let req = self.cms.request(RequestOptions::default());
        let req = req.with(|parts| parts.query = Arc::new(edits));
        let args = UpdateById::new("media", doc.id().unwrap(), Document::new());
        self.cms
            .update_by_id(args.req(&req).override_access(true))
            .await
    }

    fn read(&self, doc: &Document, path: &str) -> Vec<u8> {
        let name = doc.at(path).and_then(Value::as_str).unwrap();
        fs::read(self.directory.join(name)).unwrap()
    }
}

fn file(name: &str, data: Bytes) -> File {
    let (_, extension) = name.split_once('.').unwrap();
    File {
        name: name.into(),
        mimetype: format!("image/{}", extension.replace("jpg", "jpeg")),
        size: data.len() as u64,
        data,
        ..File::default()
    }
}

fn size(doc: &Document, path: &str) -> [i64; 2] {
    ["width", "height"].map(|side| {
        let side = doc.at(&format!("{path}{side}"));
        side.and_then(Value::as_i64).unwrap_or_default()
    })
}

fn animation(frames: u8) -> Bytes {
    let mut data = Vec::new();
    let mut encoder = GifEncoder::new(&mut data);
    encoder.set_repeat(Repeat::Infinite).unwrap();
    for frame in 0..frames {
        let picture = RgbaImage::from_pixel(40, 600, Rgba([frame * 8, 90, 120, 255]));
        let delay = Delay::from_numer_denom_ms(100, 1);
        let frame = Frame::from_parts(picture, 0, 0, delay);
        encoder.encode_frame(frame).unwrap();
    }
    drop(encoder);
    data.into()
}

#[tokio::test]
async fn a_crop_is_cut_from_the_upright_photo() {
    let media = Media::new("crop", SharpCollection::new()).await;
    for (turn, extension) in TURNS.flat_map(|turn| ["jpg", "png"].map(|end| (turn, end))) {
        let name = format!("{turn}.{extension}");
        let doc = media.create(&name, turned(extension, turn)).await.unwrap();
        assert_eq!(size(&doc, ""), [60, 80], "{name}");

        let quarter = media.crop(&doc, HALF).await.unwrap();
        assert_eq!(size(&quarter, ""), [30, 40], "{name}");
        assert_eq!(size(&quarter, "original."), [60, 80], "{name}");
        assert_eq!(
            corners(&media.read(&quarter, "filename")),
            ["green"; 4],
            "{name}"
        );

        let tall = media.crop(&doc, [0, 4, 60, 72]).await.unwrap();
        assert_eq!(size(&tall, ""), [60, 72], "{name}");
        assert_eq!(corners(&media.read(&tall, "filename")), ALL, "{name}");
    }
}

#[tokio::test]
async fn a_photo_saved_with_its_stored_size_is_cut_in_the_right_place() {
    let media = Media::new("older", SharpCollection::new()).await;
    for has_original in [true, false] {
        let name = format!("{has_original}.jpg");
        let mut older = media.create(&name, turned("jpg", 6)).await.unwrap();
        for id in ["id", "createdAt", "updatedAt"] {
            older.shift_remove(id);
        }
        let turn = |doc: &mut Document| {
            doc.insert("width".into(), 80.into());
            doc.insert("height".into(), 60.into());
        };
        turn(&mut older);
        if has_original {
            let details = ["filename", "filesize", "height", "mimeType", "url", "width"];
            let original = details.map(|name| (name.to_owned(), older[name].clone()));
            older.insert("original".into(), Document::from_iter(original).into());
        } else {
            older.shift_remove("original");
        }
        let args = db::Create::new("media", older);
        let created = media.cms.db.create(&db::DbContext::default(), args).await;
        let doc = media.crop(&created.unwrap(), HALF).await.unwrap();
        assert_eq!(size(&doc, ""), [30, 40]);
        assert_eq!(size(&doc, "original."), [60, 80]);
        assert_eq!(corners(&media.read(&doc, "filename")), ["green"; 4]);
        let whole = media.crop(&doc, [0, 0, 60, 80]).await.unwrap();
        assert_eq!(size(&whole, ""), [60, 80]);
        assert!(whole.at("_transforms.crop").is_none());
    }
}

#[tokio::test]
async fn sizes_are_measured_on_the_upright_photo() {
    let sizes = SharpCollection::new().variants([
        ImageSize::new("wide").width(70),
        ImageSize::new("tall").height(70),
        ImageSize::new("cut").width(40).height(30),
    ]);
    let media = Media::new("sizes", sizes).await;
    for (turn, extension) in
        TURNS.flat_map(|turn| ["jpg", "png", "tiff", "webp"].map(|end| (turn, end)))
    {
        let name = format!("{turn}.{extension}");
        let point = document! { "focalX": 50, "focalY": 100 };
        let file = file(&name, turned(extension, turn));
        let args = Create::new("media", point).file(file).override_access(true);
        let doc = media.cms.create(args).await.unwrap();
        assert!(doc.text("variants.wide.filename").is_none(), "{name}");
        assert_eq!(size(&doc, "variants.tall.")[1], 70, "{name}");
        assert_eq!(size(&doc, "variants.cut."), [40, 30], "{name}");
        let cut = media.read(&doc, "variants.cut.filename");
        assert_eq!(
            corners(&cut),
            ["blue", "yellow", "blue", "yellow"],
            "{name}"
        );
    }
}

#[tokio::test]
async fn long_animations_keep_their_format_instead_of_becoming_avif() {
    let format = |name: &str| document! { "format": name };
    let size = |name: &str| ImageSize::new(name).width(20).format_options(format(name));
    let sizes = SharpCollection::new()
        .format_options(format("avif"))
        .variants(["avif", "gif", "jpeg", "webp"].map(size));
    let media = Media::new("animated", sizes).await;
    let doc = media.create("a.gif", animation(30)).await.unwrap();
    assert_eq!(doc.text("mimeType"), Some("image/gif"));
    assert_eq!(self::size(&doc, ""), [40, 600]);
    assert!(doc.at("variants.avif.filename").unwrap().is_null());
    for name in ["gif", "jpeg", "webp"] {
        let path = format!("variants.{name}.");
        assert_eq!(self::size(&doc, &path), [20, 300], "{name}");
    }
    let still = media.create("b.gif", animation(1)).await.unwrap();
    assert_eq!(still.text("mimeType"), Some("image/avif"));
    assert_eq!(self::size(&still, "variants.avif."), [20, 300]);
}

#[tokio::test]
async fn a_size_limit_applies_after_a_crop_when_asked() {
    for (name, resizes, expected) in [("kept", false, [30, 40]), ("limited", true, [15, 20])] {
        let limit = document! { "width": 15, "withoutEnlargement": true };
        let sizes = SharpCollection::new()
            .resize_after_crop(resizes)
            .resize_options(limit);
        let media = Media::new(name, sizes).await;
        let doc = media.create("a.jpg", turned("jpg", 6)).await.unwrap();
        assert_eq!(size(&doc, ""), [15, 20]);
        let cropped = media.crop(&doc, HALF).await.unwrap();
        assert_eq!(size(&cropped, ""), expected);
        assert_eq!(corners(&media.read(&cropped, "filename")), ["green"; 4]);
        let small = media.crop(&doc, [30, 0, 10, 10]).await.unwrap();
        assert_eq!(size(&small, ""), [10, 10]);
    }
}

#[tokio::test]
async fn a_failed_upload_tells_a_hook_the_reason() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let hook = move |args: AfterErrorArgs| -> Result<Option<AfterErrorResult>> {
        let source = args.error.source.as_ref().map(ToString::to_string);
        log.lock().unwrap().push(source);
        Ok(None)
    };
    let fails = document! { "width": -1 };
    let sizes = SharpCollection::new().resize_options(fails);
    let media = Media::with("reason", sizes, |config| config.after_error(hook)).await;
    let mut body = b"--b\r\ncontent-disposition: form-data; name=\"file\"; filename=\"a.jpg\"\r\n\
                     content-type: image/jpeg\r\n\r\n"
        .to_vec();
    body.extend(turned("jpg", 1));
    body.extend(b"\r\n--b--\r\n");
    let request = Request::post("/api/media")
        .header("content-type", "multipart/form-data; boundary=b")
        .body(Body::from(Bytes::from(body)));
    let response = handle(&media.cms, request.unwrap()).await;
    let (head, body) = response.into_parts();
    let body = body.collect(usize::MAX).await.unwrap();
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(head.status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body["errors"],
        json!([{ "message": "There was a problem while uploading the file." }])
    );
    let seen = seen.lock().unwrap();
    let reason = seen[0].as_deref().unwrap();
    assert!(reason.ends_with("for width but received -1 of type number"));
}
