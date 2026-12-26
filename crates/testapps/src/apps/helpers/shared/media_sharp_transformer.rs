use cargohold::{ImageSize, SharpCollection, SharpTransformer, sharp_transformer};

pub fn media_sharp_transformer(media_slug: &str) -> SharpTransformer {
    let square = |name: &str, side| ImageSize::new(name).height(side).width(side);
    let options = SharpCollection::new()
        .crop(true)
        .focal_point(true)
        .variants([
            square("thumbnail", 200),
            square("medium", 800),
            square("large", 1200),
        ]);
    sharp_transformer().collection(media_slug, options)
}
