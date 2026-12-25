use cargohold::{
    Document, ImageSize, SharpCollection, SharpDynamic, SharpTransformer, document,
    images::{Format, WithMetadataArgs},
    sharp_transformer,
};

fn size(name: &str, width: i64, height: i64) -> ImageSize {
    ImageSize::new(name).width(width).height(height)
}

fn fit(name: &str, fit: &str, width: i64, height: i64) -> ImageSize {
    size(name, width, height).other(document! { "fit": fit })
}

fn format(format: &str) -> Document {
    document! { "format": format, "options": { "quality": 90 } }
}

fn focal_tests() -> Vec<ImageSize> {
    vec![
        size("focalTest", 400, 300),
        size("focalTest2", 600, 300),
        size("focalTest3", 900, 300),
    ]
}

fn gifs() -> [ImageSize; 2] {
    [
        size("small", 100, 100).format_options(format("gif")),
        size("large", 1000, 1000).format_options(format("gif")),
    ]
}

fn small_square() -> Document {
    document! { "height": 200, "position": "center", "width": 200 }
}

fn media() -> SharpCollection {
    let mut variants = vec![
        ImageSize::new("maintainedAspectRatio")
            .crop("center")
            .format_options(format("png"))
            .position("center")
            .width(1024),
        ImageSize::new("differentFormatFromMainImage")
            .format_options(format("jpg"))
            .width(200),
        ImageSize::new("maintainedImageSize"),
        ImageSize::new("maintainedImageSizeWithNewFormat").format_options(format("jpg")),
        size("accidentalSameSize", 320, 80).position("top"),
        size("tablet", 640, 480),
        size("mobile", 320, 240).crop("left top"),
        size("icon", 16, 16),
    ];
    variants.extend(focal_tests());
    variants.extend([
        size("focalTest4", 300, 400),
        size("focalTest5", 300, 600),
        size("focalTest6", 300, 800),
        size("focalTest7", 300, 300),
        ImageSize::new("undefinedHeight").width(300),
    ]);
    SharpCollection::new()
        .format_options(format("png"))
        .variants(variants)
}

fn animated() -> SharpCollection {
    SharpCollection::new()
        .resize_options(small_square())
        .variants([
            size("squareSmall", 480, 480)
                .position("centre")
                .without_enlargement(false),
            ImageSize::new("undefinedHeight").width(300),
            ImageSize::new("undefinedWidth").height(300),
            ImageSize::new("undefinedAll"),
            size("focalCrop", 300, 150).without_enlargement(false),
        ])
}

fn enlarge() -> SharpCollection {
    SharpCollection::new().variants([
        size("accidentalSameSize", 320, 80).without_enlargement(false),
        size("sameSizeWithNewFormat", 320, 80)
            .format_options(format("jpg"))
            .without_enlargement(false),
        size("resizedLarger", 640, 480).without_enlargement(false),
        size("resizedSmaller", 180, 50),
        fit("widthLowerHeightLarger", "contain", 300, 300),
        ImageSize::new("undefinedHeightWithoutEnlargement").width(4000),
    ])
}

fn reduce() -> SharpCollection {
    let without_reduction = || document! { "withoutReduction": true };
    SharpCollection::new().variants([
        size("accidentalSameSize", 320, 80).without_enlargement(false),
        size("sameSizeWithNewFormat", 320, 80)
            .format_options(format("jpg"))
            .other(without_reduction()),
        size("resizedLarger", 640, 480),
        size("resizedSmaller", 180, 50).other(without_reduction()),
    ])
}

fn trim() -> SharpCollection {
    let options = document! { "background": "#000000", "threshold": 50 };
    SharpCollection::new().trim_options(0).variants([
        ImageSize::new("trimNumber").trim_options(0).width(1024),
        ImageSize::new("trimString").trim_options(0).width(1024),
        ImageSize::new("trimOptions")
            .trim_options(options)
            .width(1024),
    ])
}

fn admin_props() -> SharpCollection {
    SharpCollection::new().variants([
        size("one", 200, 200).admin(document! { "disabled": { "column": true, "filter": true } }),
        size("two", 300, 300).admin(document! { "disabled": { "column": true } }),
        size("three", 400, 400).admin(document! { "disabled": { "filter": true } }),
        size("four", 300, 400),
    ])
}

fn with_fields() -> SharpCollection {
    let carousel = [
        (100, 100),
        (150, 100),
        (100, 150),
        (200, 120),
        (120, 200),
        (250, 250),
        (320, 180),
        (180, 320),
        (400, 300),
        (300, 400),
        (500, 200),
        (200, 500),
        (640, 360),
        (360, 640),
        (128, 128),
        (96, 96),
        (64, 64),
        (800, 450),
        (450, 800),
        (1000, 1000),
    ];
    let mut variants = vec![
        size("thumbnail", 300, 300).crop("centre"),
        size("card", 768, 512),
        size("hero", 1920, 1080),
    ];
    let carousel = carousel.into_iter().zip(1..);
    variants.extend(
        carousel.map(|((width, height), number)| size(&format!("carousel{number}"), width, height)),
    );
    SharpCollection::new().crop(true).variants(variants)
}

pub fn transformer() -> SharpTransformer {
    let variants = |variants: Vec<ImageSize>| SharpCollection::new().variants(variants);
    sharp_transformer()
        .collection(
            "admin-thumbnail-size",
            variants(vec![size("small", 100, 100), size("medium", 200, 200)]),
        )
        .collection(
            "client-upload-temp-file",
            variants(vec![size("thumbnail", 50, 50)]),
        )
        .collection(
            "file-access-media",
            variants(vec![size("thumbnail", 100, 100)]),
        )
        .collection(
            "gif-resize",
            SharpCollection::new()
                .format_options(document! { "format": "gif" })
                .resize_options(small_square())
                .variants(gifs()),
        )
        .collection("filename-compound-index", variants(gifs().into()))
        .collection(
            "no-image-sizes",
            SharpCollection::new().resize_options(small_square()),
        )
        .collection(
            "object-fit",
            variants(vec![
                fit("fitContain", "contain", 400, 300),
                fit("fitInside", "inside", 300, 400),
                fit("fitCover", "cover", 900, 300),
                fit("fitOutside", "outside", 900, 200),
            ]),
        )
        .collection(
            "with-meta-data",
            variants(vec![size("sizeOne", 400, 300)]).with_metadata(true),
        )
        .collection(
            "without-meta-data",
            variants(vec![size("sizeTwo", 300, 400)]).with_metadata(false),
        )
        .collection(
            "with-only-jpeg-meta-data",
            variants(vec![size("sizeThree", 300, 400).without_enlargement(false)])
                .with_metadata_when(|args: WithMetadataArgs| args.metadata.format == Format::Jpeg),
        )
        .collection("crop-only", variants(focal_tests()).focal_point(false))
        .collection("focal-only", variants(focal_tests()).crop(false))
        .collection(
            "image-sizes-only",
            variants(vec![size("sizeOne", 400, 300), size("sizeTwo", 300, 400)])
                .crop(false)
                .focal_point(false),
        )
        .collection(
            "focal-no-sizes",
            SharpCollection::new().crop(false).focal_point(true),
        )
        .collection("media", media())
        .collection("animated-type-media", animated())
        .collection("enlarge", enlarge())
        .collection(
            "without-enlarge",
            SharpCollection::new().resize_options(
                document! { "width": 1000, "fit": "inside", "withoutEnlargement": true },
            ),
        )
        .collection("reduce", reduce())
        .collection("media-trim", trim())
        .collection(
            "custom-file-name-media",
            variants(vec![size("custom", 500, 500).generate_image_name(|args| {
                format!(
                    "{}-{}x{}.{}",
                    args.size_name, args.width, args.height, args.extension
                )
            })]),
        )
        .collection(
            "constructor-options",
            SharpCollection::new().constructor_options(document! { "limitInputPixels": 100 }),
        )
        .collection("media-with-image-size-admin-props", admin_props())
        .collection("media-with-fields", with_fields())
        .dynamic(SharpDynamic {
            collections: Some(vec!["media".into()]),
            ..SharpDynamic::default()
        })
}
