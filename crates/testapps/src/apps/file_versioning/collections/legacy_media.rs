use cargohold::{Collection, number, text};

pub fn legacy_media() -> Collection {
    Collection::new("file-versioned-media")
        .field(text("alt"))
        .field(text("url"))
        .field(text("thumbnailURL"))
        .field(text("filename").index().unique())
        .field(text("mimeType"))
        .field(number("filesize"))
        .field(number("width"))
        .field(number("height"))
        .field(number("focalX"))
        .field(number("focalY"))
        .versions(true)
}
