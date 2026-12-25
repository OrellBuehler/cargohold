use cargohold::{ImageSize, SharpCollection, SharpTransformer, document, sharp_transformer};

use crate::apps::helpers::shared::storage_media_sharp_options::storage_media_sharp_options;

pub fn transformer() -> SharpTransformer {
    let small = || SharpCollection::new().variants([ImageSize::new("small").width(100)]);
    let format =
        |format: &str| SharpCollection::new().format_options(document! { "format": format });
    sharp_transformer()
        .collection("media", storage_media_sharp_options())
        .collection("media-with-overwrite", storage_media_sharp_options())
        .collection(
            "test-metadata",
            format("webp").variants([ImageSize::new("thumbnail").width(300)]),
        )
        .collection("versioned-converted-cloud-media", format("jpeg"))
        .collection("versioned-public-variant-cloud-media", small())
        .collection("versioned-s3-media", small())
}
