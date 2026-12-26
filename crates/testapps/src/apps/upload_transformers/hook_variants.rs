use cargohold::{
    CanTransformArgs, Config, Error, File, FileSource, ImageSize, Result, TransformFileArgs,
    TransformPlan, TransformVariantArgs, TransformedFile, TransformedVariant, UploadTransformer,
    Value, json, register_upload_variants,
};

use crate::apps::{
    helpers::shared::test_file::test_file, upload_transformers::transformers::renamed,
};

const SVG_STAMP: &str = "<!-- svg-stamp-stage -->";

type Registered = &'static [(&'static str, &'static [&'static str])];

async fn png() -> Result<File> {
    Ok(renamed(
        "frame.png",
        test_file("upload-transformers/image.png").await?,
    ))
}

async fn png_with(text: &str) -> Result<File> {
    let file = png().await?;
    let data = [&file.data[..], text.as_bytes()].concat();
    Ok(File {
        size: data.len() as u64,
        data: data.into(),
        ..file
    })
}

async fn svg(path: &str, name: &str) -> Result<File> {
    let file = test_file(path).await?;
    Ok(File {
        name: name.into(),
        mimetype: "image/svg+xml".into(),
        ..file
    })
}

async fn text_of(source: &FileSource) -> Result<String> {
    let data = source.read(None).await?;
    Ok(String::from_utf8_lossy(&data).into_owned())
}

fn large(file: File) -> TransformedVariant {
    TransformedVariant {
        file,
        height: Some(1600),
        width: Some(1600),
    }
}

fn is_text(args: &CanTransformArgs, field: &str, text: &str) -> bool {
    args.doc.get(field).is_some_and(|value| value == text)
}

fn is_on(value: Option<&Value>) -> bool {
    value == Some(&Value::Bool(true))
}

fn is_hook_variant_media(args: &CanTransformArgs) -> bool {
    args.collection_slug == "hook-variant-media"
}

fn owner(slug: &'static str, mime_type: &str, registered: Registered) -> UploadTransformer {
    UploadTransformer::new(slug)
        .init(move |config: Config| {
            let collections = registered.iter().map(|(collection, variants)| {
                let variants = variants.iter().map(|name| match *name {
                    "square" => {
                        ImageSize::new("square").uses_transform_keys(vec!["focalPoint".into()])
                    }
                    name => ImageSize::new(name),
                });
                (*collection, variants.collect())
            });
            register_upload_variants(config, slug, collections)
        })
        .mime_types([mime_type])
}

async fn poster(args: TransformVariantArgs) -> Result<Option<TransformedVariant>> {
    let behaviour = args.doc.get("posterBehaviour").and_then(Value::as_str);
    let xml = "uploads/svgWithXml.svg";
    let file = match behaviour {
        Some("skip") => return Ok(None),
        Some("throw") => return Err(Error::internal("poster: cannot read this video")),
        Some("no-size") => png().await?,
        Some("pdf") => renamed("frame.pdf", test_file("uploads/test-pdf.pdf").await?),
        Some("svg") => svg("uploads/image.svg", "frame.svg").await?,
        Some("svg-with-xml-declaration") => svg(xml, "frame.svg").await?,
        Some("svg-without-extension") => svg("uploads/image.svg", "frame").await?,
        Some("no-file") => File::default(),
        _ => return Ok(Some(large(png().await?))),
    };
    Ok(Some(file.into()))
}

fn square_can_transform(args: CanTransformArgs) -> TransformPlan {
    let claims = match args.mime_type.as_str() {
        "image/svg+xml" => vec!["crop".into()],
        _ => Vec::new(),
    };
    TransformPlan {
        can_transform: is_text(&args, "posterBehaviour", "focal-point"),
        handled_transform_keys: claims,
        options: None,
    }
}

async fn square_poster(args: TransformVariantArgs) -> Result<TransformedVariant> {
    let transforms = args.doc.get("_transforms");
    let point = transforms.and_then(|transforms| transforms.get("focalPoint"));
    let point = point
        .cloned()
        .unwrap_or_else(|| json!({ "x": 50, "y": 50 }));
    let text = format!("focal-point:{},{}", point["x"], point["y"]);
    Ok(large(png_with(&text).await?))
}

async fn svg_thumbnail(args: TransformVariantArgs) -> Result<TransformedVariant> {
    if !is_on(args.doc.get("stampSvg")) {
        return Ok(large(png().await?));
    }
    let data = text_of(&args.original_source).await?;
    Ok(File {
        name: "thumbnail.svg".into(),
        mimetype: "image/svg+xml".into(),
        size: data.len() as u64,
        data: data.into(),
        ..File::default()
    }
    .into())
}

async fn stamp_svg(args: TransformFileArgs) -> Result<TransformedFile> {
    let data = text_of(&args.source).await? + SVG_STAMP;
    Ok(TransformedFile {
        file: Some(File {
            name: args.source.filename.clone(),
            mimetype: args.source.mime_type.clone(),
            size: data.len() as u64,
            data: data.into(),
            ..File::default()
        }),
        ..TransformedFile::default()
    })
}

async fn large_png(_: TransformVariantArgs) -> Result<TransformedVariant> {
    Ok(large(png().await?))
}

fn unchanged(_: TransformFileArgs) -> TransformedFile {
    TransformedFile::default()
}

pub fn watermark_stage() -> UploadTransformer {
    UploadTransformer::new("watermark-stage")
        .can_transform(|args: CanTransformArgs| {
            let slugs = ["converted-variant-media", "variant-media"];
            let is_enabled = args.req.context.get("isWatermarkStageEnabled");
            slugs.contains(&args.collection_slug.as_str()) && is_on(is_enabled.as_ref())
        })
        .mime_types(["image/*"])
        .transform_file(async |args: TransformFileArgs| -> Result<_> {
            let is_complete = args.req.context.get("isWatermarkStageComplete");
            if !is_on(is_complete.as_ref()) {
                return Ok(TransformedFile::default());
            }
            let data = args.source.read(None).await?;
            Ok(TransformedFile {
                file: Some(File {
                    name: args.source.filename.clone(),
                    mimetype: args.source.mime_type.clone(),
                    size: data.len() as u64,
                    data,
                    ..File::default()
                }),
                is_complete: true,
                transforms: None,
            })
        })
}

pub fn transformers() -> [UploadTransformer; 10] {
    [
        owner(
            "poster",
            "video/mp4",
            &[
                ("hook-variant-media", &["thumbnail"]),
                ("versioned-hook-variant-media", &["thumbnail"]),
            ],
        )
        .can_transform(|args: CanTransformArgs| TransformPlan {
            can_transform: !is_text(&args, "posterBehaviour", "ineligible"),
            options: Some(json!({ "frame": 1 })),
            ..TransformPlan::default()
        })
        .transform_variant(poster),
        owner(
            "square-poster",
            "video/mp4",
            &[("versioned-hook-variant-media", &["square"])],
        )
        .mime_types(["image/svg+xml", "video/mp4"])
        .can_transform(square_can_transform)
        .transform_file(unchanged)
        .transform_variant(square_poster),
        owner("blur", "video/*", &[("hook-variant-media", &["blurhash"])])
            .can_transform(|args: CanTransformArgs| !is_text(&args, "blurBehaviour", "ineligible"))
            .transform_variant(large_png),
        owner(
            "image-blurhash",
            "image/png",
            &[("image-hook-media", &["blurhash"])],
        )
        .transform_variant(large_png),
        owner(
            "frames",
            "video/*",
            &[("no-local-storage-hook-variant-media", &["front", "back"])],
        )
        .transform_variant(async |args: TransformVariantArgs| -> Result<_> {
            Ok(large(png_with(&args.variant_name).await?))
        }),
        owner(
            "stage-owner",
            "video/mp4",
            &[("hook-variant-media", &["preview"])],
        )
        .can_transform(|args: CanTransformArgs| {
            is_hook_variant_media(&args) && is_on(args.doc.get("hasStageOwner"))
        })
        .transform_file(unchanged)
        .transform_variant(large_png),
        owner(
            "svg-thumbnail",
            "image/svg+xml",
            &[("hook-variant-media", &["thumbnail"])],
        )
        .transform_variant(svg_thumbnail),
        UploadTransformer::new("svg-stamp-stage")
            .can_transform(|args: CanTransformArgs| {
                is_hook_variant_media(&args) && is_on(args.doc.get("stampSvg"))
            })
            .mime_types(["image/svg+xml"])
            .transform_file(stamp_svg),
        UploadTransformer::new("recording-image-stage")
            .can_transform(|args: CanTransformArgs| {
                let is_ineligible = is_text(&args, "imageStageBehaviour", "ineligible");
                TransformPlan {
                    can_transform: is_hook_variant_media(&args) && !is_ineligible,
                    options: Some(json!({ "watermark": args.mime_type })),
                    ..TransformPlan::default()
                }
            })
            .mime_types(["image/png"])
            .transform_file(unchanged),
        UploadTransformer::new("recording-video-only-stage")
            .can_transform(|args: CanTransformArgs| is_hook_variant_media(&args))
            .mime_types(["video/mp4"])
            .transform_file(unchanged),
    ]
}
