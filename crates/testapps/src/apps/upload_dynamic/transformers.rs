use cargohold::{
    CanTransformArgs, Config, File, ImageSize, Result, TransformFileArgs, TransformOperation,
    TransformPlan, TransformPurpose, TransformRequestArgs, TransformedFile, TransformedRequest,
    UploadTransformer, Value,
    images::{Load, Resize, Sharp},
    register_upload_variants,
};

use crate::apps::upload_transformers::transformers::{
    answer, crop_region, image_response, param, redirect, sharp_of,
};

const COLLECTIONS: [&str; 5] = [
    "dynamic-media",
    "public-cloud-dynamic-media",
    "restricted-dynamic-media",
    "versioned-cloud-dynamic-media",
    "versioned-dynamic-media",
];

fn is_signed(args: &cargohold::Req) -> bool {
    let header = args.headers.get("x-test-sign-image");
    header.is_some_and(|header| header == "true")
}

fn can_crop_at_request(args: CanTransformArgs) -> TransformPlan {
    if !COLLECTIONS.contains(&args.collection_slug.as_str())
        || args.operation != TransformOperation::Request
    {
        return false.into();
    }
    if args.purpose == Some(TransformPurpose::PersistedDefault) {
        return TransformPlan {
            can_transform: true,
            handled_transform_keys: vec!["crop".into()],
            options: Some("persisted-default".into()),
        };
    }
    let has = |name: &str| param(&args.req, name).is_some();
    TransformPlan {
        can_transform: has("w") || is_signed(&args.req) && has("q"),
        ..TransformPlan::default()
    }
}

fn wide(image: Sharp, width: u32) -> Sharp {
    image.resize(Resize::new(Some(width), None))
}

async fn crop_at_request(args: TransformRequestArgs) -> Result<TransformedRequest> {
    let number = |name: &str| param(&args.req, name)?.parse::<u32>().ok();
    let (width, quality) = (number("w"), number("q"));
    if is_signed(&args.req) {
        let variant = args.variant_name.as_deref().unwrap_or("default");
        let mut address = format!("https://images.example.test/signed/{variant}?");
        for (name, value) in [("w", width), ("q", quality)] {
            if let Some(value) = value {
                address += &format!("{name}={value}&");
            }
        }
        address += "signature=fixture-signature";
        return Ok(answer(redirect(&address)?, true));
    }
    let image = if args.options.is_some() {
        let mut image = sharp_of(args.original_file.call(()).await?).await?;
        if let Some(crop) = crop_region(&args.doc) {
            image = image.extract(crop);
        }
        match args.variant_name.as_deref() {
            Some("card") => wide(image, 400),
            _ => image,
        }
    } else {
        let image = sharp_of(args.source_file.call(()).await?).await?;
        wide(image, width.unwrap_or(1))
    };
    let response = image_response(image.encode()?.data, &args.mime_type)?;
    Ok(answer(response, false))
}

fn is_enabled(args: &CanTransformArgs, name: &str) -> bool {
    args.operation == TransformOperation::Upload
        && args.req.context.get(name) == Some(Value::Bool(true))
}

fn can_crop_at_upload(args: CanTransformArgs) -> TransformPlan {
    let slugs = [
        "dynamic-media",
        "versioned-cloud-dynamic-media",
        "versioned-dynamic-media",
    ];
    TransformPlan {
        can_transform: slugs.contains(&args.collection_slug.as_str())
            && is_enabled(&args, "isUploadCropEnabled"),
        handled_transform_keys: vec!["crop".into()],
        options: None,
    }
}

async fn crop_at_upload(args: TransformFileArgs) -> Result<TransformedFile> {
    let Some(crop) = crop_region(&args.doc) else {
        return Ok(TransformedFile::default());
    };
    let image = Sharp::new(args.source.read(None).await?, Load::default());
    let data = image.extract(crop).encode()?.data;
    Ok(TransformedFile {
        file: Some(File {
            name: args.source.filename.clone(),
            mimetype: args.source.mime_type.clone(),
            size: data.len() as u64,
            data,
            ..File::default()
        }),
        ..TransformedFile::default()
    })
}

pub fn transformers() -> [UploadTransformer; 4] {
    [
        UploadTransformer::new("upload-crop")
            .can_transform(can_crop_at_upload)
            .mime_types(["image/*"])
            .transform_file(crop_at_upload),
        UploadTransformer::new("upload-stage")
            .can_transform(|args: CanTransformArgs| {
                args.collection_slug == "dynamic-media" && is_enabled(&args, "isUploadStageEnabled")
            })
            .mime_types(["image/*"])
            .transform_file(|_: TransformFileArgs| TransformedFile::default()),
        UploadTransformer::new("request-crop")
            .can_transform(can_crop_at_request)
            .handle_request(crop_at_request)
            .init(|config: Config| {
                let slugs = [
                    "dynamic-media",
                    "restricted-dynamic-media",
                    "versioned-dynamic-media",
                    "versioned-cloud-dynamic-media",
                ];
                let collections = slugs.map(|slug| (slug, vec![ImageSize::new("card")]));
                register_upload_variants(config, "request-crop", collections)
            })
            .mime_types(["image/*"]),
        UploadTransformer::new("declined-archive")
            .can_transform(|_: CanTransformArgs| false)
            .handle_request(|_: TransformRequestArgs| TransformedRequest::default())
            .init(|config: Config| {
                let archive = vec![ImageSize::new("archive")];
                let collections = [("versioned-dynamic-media", archive)];
                register_upload_variants(config, "declined-archive", collections)
            })
            .mime_types(["video/*"]),
    ]
}
