use cargohold::{
    CanTransformArgs, Config, Document, Error, File, ImageSize, Req, Response, Result,
    SharpCollection, SharpDynamic, TransformFileArgs, TransformOperation, TransformPlan,
    TransformPurpose, TransformRequestArgs, TransformedFile, TransformedRequest, UploadTransformer,
    Value, document,
    images::{Fit, Load, Region, Sharp},
    register_upload_variants, sharp_transformer,
};
use http::{
    HeaderValue, StatusCode,
    header::{CONTENT_TYPE, LOCATION},
};

use crate::apps::upload_transformers::{contract, hook_variants};

pub fn param(req: &Req, name: &str) -> Option<String> {
    let pairs = req.uri.query()?.split('&');
    let mut pairs = pairs.map(|pair| pair.split_once('=').unwrap_or((pair, "")));
    let (_, value) = pairs.find(|(key, _)| *key == name)?;
    Some(value.to_owned())
}

pub fn image_response(data: impl Into<cargohold::Body>, mime_type: &str) -> Result<Response> {
    let mut response = Response::new(data.into());
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_str(mime_type)?);
    Ok(response)
}

pub fn redirect(address: &str) -> Result<Response> {
    let mut response = Response::default();
    *response.status_mut() = StatusCode::FOUND;
    let headers = response.headers_mut();
    headers.insert(LOCATION, HeaderValue::from_str(address)?);
    Ok(response)
}

pub fn answer(response: Response, is_complete: bool) -> TransformedRequest {
    TransformedRequest {
        is_complete,
        response: Some(response),
    }
}

pub fn crop_region(doc: &Document) -> Option<Region> {
    let crop = doc.get("_transforms")?.get("crop")?;
    let side = |name: &str| Some(crop.get(name)?.as_u64()? as u32);
    Some(Region {
        left: side("x")?,
        top: side("y")?,
        width: side("width")?,
        height: side("height")?,
    })
}

pub async fn sharp_of(response: Response) -> Result<Sharp> {
    let data = response.into_body().collect(usize::MAX).await?;
    Ok(Sharp::new(data, Load::default()))
}

fn pdf_transformer(slug: &str, name: &'static str) -> UploadTransformer {
    UploadTransformer::new(slug)
        .can_transform(move |args: CanTransformArgs| param(&args.req, name).is_some())
        .mime_types(["application/pdf"])
}

async fn append_suffix(args: TransformRequestArgs) -> Result<TransformedRequest> {
    let (parts, body) = args.source_file.call(()).await?.into_parts();
    let text = body.collect(usize::MAX).await?;
    let text = String::from_utf8_lossy(&text) + "-suffix";
    let text = text.into_owned();
    Ok(answer(Response::from_parts(parts, text.into()), false))
}

async fn uppercase(args: TransformRequestArgs) -> Result<TransformedRequest> {
    let (parts, body) = args.source_file.call(()).await?.into_parts();
    let text = body.collect(usize::MAX).await?;
    let text = String::from_utf8_lossy(&text).to_uppercase();
    let unknown_to_node = [('\u{a7dd}', "\u{277}"), ('\u{a7e2}', "\u{27c}")];
    let text = unknown_to_node
        .iter()
        .fold(text, |text, (new, old)| text.replace(*new, old));
    Ok(answer(Response::from_parts(parts, text.into()), true))
}

fn redirects(_: TransformRequestArgs) -> Result<TransformedRequest> {
    Ok(answer(redirect("https://example.com/redirected")?, true))
}

fn fails(_: TransformRequestArgs) -> Result<TransformedRequest> {
    Err(Error::internal("fake transformer failure"))
}

async fn fails_after_source(args: TransformRequestArgs) -> Result<TransformedRequest> {
    args.source_file.call(()).await?;
    Err(Error::internal("fake failure after consuming the source"))
}

async fn consumes_source(args: TransformRequestArgs) -> Result<TransformedRequest> {
    args.source_file.call(()).await?;
    Ok(TransformedRequest::default())
}

fn replace_file() -> UploadTransformer {
    UploadTransformer::new("replace-file")
        .can_transform(|_: CanTransformArgs| false)
        .mime_types(["application/json"])
        .transform_file(|_: TransformFileArgs| TransformedFile::default())
}

fn request_can_transform(args: CanTransformArgs) -> TransformPlan {
    let slugs = ["request-variants-media", "unstored-request-variants-media"];
    let declines = args.req.context.get("declineRequestVariants");
    TransformPlan {
        can_transform: slugs.contains(&args.collection_slug.as_str())
            && args.operation == TransformOperation::Request
            && args.purpose == Some(TransformPurpose::PersistedDefault)
            && declines != Some(Value::Bool(true)),
        handled_transform_keys: vec!["crop".into(), "focalPoint".into()],
        options: None,
    }
}

async fn request_variant(args: TransformRequestArgs) -> Result<TransformedRequest> {
    let mut image = sharp_of(args.original_file.call(()).await?).await?;
    if let Some(crop) = crop_region(&args.doc) {
        image = image.extract(crop);
    }
    let response = image_response(image.encode()?.data, &args.mime_type)?;
    Ok(answer(response, false))
}

fn request_variants() -> UploadTransformer {
    UploadTransformer::new("request-variants")
        .can_transform(request_can_transform)
        .handle_request(request_variant)
        .init(|config: Config| {
            let variants = || vec![ImageSize::new("card")];
            register_upload_variants(
                config,
                "request-variants",
                [
                    ("request-variants-media", variants()),
                    ("unstored-request-variants-media", variants()),
                ],
            )
        })
        .mime_types(["image/png"])
}

fn request_time_owner(
    slug: &'static str,
    mime_type: &str,
    variant: &'static str,
) -> UploadTransformer {
    UploadTransformer::new(slug)
        .can_transform(|args: CanTransformArgs| {
            args.collection_slug == "several-owners-media"
                && args.operation == TransformOperation::Request
                && args.purpose == Some(TransformPurpose::PersistedDefault)
        })
        .handle_request(async |args: TransformRequestArgs| -> Result<_> {
            Ok(answer(args.original_file.call(()).await?, false))
        })
        .init(move |config: Config| {
            let variants = vec![ImageSize::new(variant)];
            register_upload_variants(config, slug, [("several-owners-media", variants)])
        })
        .mime_types([mime_type])
}

fn size(name: &str, side: i64) -> ImageSize {
    ImageSize::new(name).height(side).width(side)
}

fn copied(transformer: UploadTransformer) -> UploadTransformer {
    let original = transformer.clone();
    transformer.can_transform(move |args: CanTransformArgs| {
        let can_transform = original.can_transform.clone();
        async move {
            match can_transform {
                Some(can_transform) => can_transform.call(args).await,
                None => Ok(true.into()),
            }
        }
    })
}

pub fn transformers() -> Vec<UploadTransformer> {
    let only = |slug: &str| SharpDynamic {
        collections: Some(vec![slug.into()]),
        ..SharpDynamic::default()
    };
    let webp = document! { "format": { "id": "webp" } };
    let badge = size("square", 50)
        .generate_image_name(|args| format!("{}-badge.{}", args.original_name, args.extension));
    let sharp_variants = sharp_transformer()
        .slug("sharp-variants")
        .collection(
            "variant-media",
            SharpCollection::new().variants([size("thumbnail", 100)]),
        )
        .collection(
            "converted-variant-media",
            SharpCollection::new().variants([size("webp", 50).format_options(webp)]),
        )
        .collection(
            "several-owners-media",
            SharpCollection::new().variants([size("thumbnail", 100), badge]),
        );
    let sharp_hook_media = sharp_transformer().slug("sharp-hook-media").collection(
        "hook-variant-media",
        SharpCollection::new().variants([size("thumbnail", 100), size("card", 300)]),
    );
    let outside = SharpDynamic {
        fit: Fit::Outside,
        ..only("outside-fit-media")
    };
    let previews = sharp_transformer().dynamic(only("resize-preview-media"));
    let mut transformers = vec![
        hook_variants::watermark_stage(),
        copied(copied(previews.into())),
        sharp_transformer()
            .slug("sharp-outside")
            .dynamic(outside)
            .into(),
        sharp_variants.into(),
        sharp_hook_media.into(),
    ];
    transformers.extend(hook_variants::transformers());
    transformers.extend([
        request_variants(),
        pdf_transformer("append-suffix", "suffix").handle_request(append_suffix),
        pdf_transformer("uppercase", "uppercase").handle_request(uppercase),
        pdf_transformer("redirect", "redirect").handle_request(redirects),
        pdf_transformer("noop", "noop")
            .handle_request(|_: TransformRequestArgs| TransformedRequest::default()),
        pdf_transformer("throw", "throwerror").handle_request(fails),
        pdf_transformer("source-error", "sourceerror").handle_request(fails_after_source),
        pdf_transformer("consume-without-response", "consumenoresponse")
            .handle_request(consumes_source),
        replace_file(),
        contract::transformer(),
        request_time_owner("pdf-preview", "application/pdf", "preview"),
        request_time_owner("pdf-cover", "application/pdf", "cover"),
        request_time_owner("png-badge", "image/png", "badge"),
    ]);
    transformers
}

pub fn renamed(name: &str, file: File) -> File {
    File {
        name: name.into(),
        ..file
    }
}
