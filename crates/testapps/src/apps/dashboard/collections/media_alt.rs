use cargohold::{Collection, CollectionAdmin, Labels, Upload, text};

pub fn media_alt() -> Collection {
    Collection::new("media-alt")
        .admin(
            CollectionAdmin::new()
                .group("Dashboard Data")
                .use_as_title("description"),
        )
        .field(text("description").required())
        .labels(Labels::new("Media Alt", "Media Alts"))
        .upload(Upload::new().mime_types(["image/*", "application/pdf"]))
}
