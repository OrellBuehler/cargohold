use cargohold::{Collection, Upload, text};

pub fn media_collection() -> Collection {
    Collection::new("media")
        .create_access(|_| true)
        .read_access(|_| true)
        .field(
            text("alt")
                .default_value("Accessibility test image")
                .required(),
        )
        .upload(Upload::new().mime_types(["image/*"]))
        .versions(false)
}
