use cargohold::{
    ByteRange, Config, ImageSize, Result, TransformVariantArgs, TransformedVariant, file_at,
    register_upload_variants,
};

use crate::apps::upload_transformers::transformers::renamed;

pub fn init(config: Config) -> Result<Config> {
    let variants = || vec![ImageSize::new("thumbnail")];
    register_upload_variants(
        config,
        "ranged-poster",
        [
            ("media-header-only-video", variants()),
            ("media-video-allow-list", variants()),
        ],
    )
}

pub async fn transform_variant(args: TransformVariantArgs) -> Result<Option<TransformedVariant>> {
    let source = &args.source;
    let mut position = 0;
    while position < source.size {
        let header = source
            .read(Some(ByteRange {
                start: position,
                end: Some(position + 15),
            }))
            .await?;
        let number = |range| {
            let bytes: &[u8] = header.get(range).unwrap_or_default();
            bytes
                .iter()
                .fold(0u64, |all, byte| all << 8 | u64::from(*byte))
        };
        let size = match number(0..4) {
            0 => source.size - position,
            1 => number(8..16),
            size => size,
        };
        if header.get(4..8) == Some(b"moov") {
            let end = Some(position + size - 1);
            source
                .read(Some(ByteRange {
                    start: position,
                    end,
                }))
                .await?;
        }
        position += size.max(8);
    }
    let poster = renamed("poster.png", file_at("../../uploads/small.png").await?);
    Ok(Some(poster.into()))
}
