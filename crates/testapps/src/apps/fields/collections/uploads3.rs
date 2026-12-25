use cargohold::{Collection, CollectionAdmin, Labels, Upload, upload};

pub fn uploads3() -> Collection {
    Collection::new("uploads3")
        .upload(Upload::new().static_dir("collections/Uploads3/uploads3"))
        .labels(Labels::new("Upload 3", "Uploads 3"))
        .admin(CollectionAdmin::new().enable_rich_text_relationship(false))
        .field(upload("media", "uploads3"))
        .versions(false)
}
