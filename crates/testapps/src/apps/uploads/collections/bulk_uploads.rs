use cargohold::{Collection, CollectionAdmin, Upload, relationship, text};

pub fn bulk_uploads_collection() -> Collection {
    Collection::new("bulk-uploads")
        .upload(Upload::new().static_dir("media"))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(relationship("relationship", ["simple-relationship"]))
        .versions(false)
}
