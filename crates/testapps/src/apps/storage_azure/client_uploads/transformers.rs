use bytes::Bytes;
use cargohold::{
    ByteRange, CanTransformArgs, Config, Error, File, ImageSize, Result, SharpCollection,
    SharpDynamic, TransformFileArgs, TransformVariantArgs, TransformedFile, TransformedVariant,
    UploadTransformer, sharp_transformer,
};
use cargohold_files::register_upload_variants;

use crate::apps::{
    helpers::shared::test_file::test_file, upload_transformers::transformers::renamed,
};

const PNG: &str = "uploads/small.png";

fn replaced(file: File) -> TransformedFile {
    TransformedFile {
        file: Some(file),
        is_complete: true,
        transforms: None,
    }
}

async fn uppercase(args: TransformFileArgs) -> Result<TransformedFile> {
    let data = args.source.read(None).await?;
    let data = String::from_utf8(data.to_vec())?.to_uppercase();
    Ok(replaced(File {
        name: args.source.filename.clone(),
        mimetype: args.source.mime_type.clone(),
        size: data.len() as u64,
        data: data.into(),
        ..File::default()
    }))
}

async fn replace_png(args: TransformFileArgs) -> Result<TransformedFile> {
    Ok(replaced(renamed(
        &args.source.filename,
        test_file(PNG).await?,
    )))
}

fn number(bytes: &Bytes, start: usize, length: usize) -> u64 {
    let bytes = bytes[start..start + length].iter();
    bytes.fold(0, |number, byte| number << 8 | u64::from(*byte))
}

fn range(start: u64, length: u64) -> Option<ByteRange> {
    let end = Some(start + length - 1);
    Some(ByteRange { start, end })
}

async fn poster(args: TransformVariantArgs) -> Result<TransformedVariant> {
    let source = &args.source;
    let mut position = 0;
    while position < source.size {
        let header = source.read(range(position, 16)).await?;
        let size = match number(&header, 0, 4) {
            0 => source.size - position,
            1 => number(&header, 8, 8),
            size => size,
        };
        if &header[4..8] == b"moov" {
            source.read(range(position, size)).await?;
        }
        position += size;
    }
    Ok(renamed("poster.png", test_file(PNG).await?).into())
}

pub fn transformers() -> Vec<UploadTransformer> {
    let thumbnail = ImageSize::new("thumbnail").height(300).width(400);
    let sharp = sharp_transformer()
        .collection(
            "media-header-only-with-sizes",
            SharpCollection::new().variants([thumbnail]),
        )
        .dynamic(SharpDynamic {
            collections: Some(vec!["media-with-doc-prefix".into()]),
            ..SharpDynamic::default()
        });
    vec![
        sharp.into(),
        UploadTransformer::new("declining")
            .can_transform(|_: CanTransformArgs| false)
            .mime_types(["audio/*"])
            .transform_file(|_: TransformFileArgs| -> Result<TransformedFile> {
                Err(Error::internal("A declining transformer ran"))
            }),
        UploadTransformer::new("uppercase-text")
            .mime_types(["text/plain"])
            .transform_file(uppercase),
        UploadTransformer::new("replace-png")
            .can_transform(|args: CanTransformArgs| args.collection_slug == "media-header-only")
            .mime_types(["image/png"])
            .transform_file(replace_png),
        UploadTransformer::new("ranged-poster")
            .mime_types(["video/mp4"])
            .init(|config: Config| {
                let variants = || vec![ImageSize::new("thumbnail")];
                register_upload_variants(
                    config,
                    "ranged-poster",
                    [
                        ("media-header-only-video", variants()),
                        ("media-video-allow-list", variants()),
                    ],
                )
            })
            .transform_variant(poster),
    ]
}
