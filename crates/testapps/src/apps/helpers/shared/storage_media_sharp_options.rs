use cargohold::{ImageSize, SharpCollection, document};

pub fn storage_media_sharp_options() -> SharpCollection {
    let cropped = |name: &str, width, height| {
        ImageSize::new(name)
            .crop("center")
            .height(height)
            .width(width)
    };
    SharpCollection::new()
        .resize_options(document! { "height": 200, "position": "center", "width": 200 })
        .variants([
            cropped("square", 400, 400),
            cropped("sixteenByNineMedium", 900, 450),
        ])
}
