use cargohold::{Collection, CollectionAdmin, Upload, document, text};

pub fn custom_upload_field_collection() -> Collection {
    Collection::new("custom-upload-field")
        .upload(Upload::new().static_dir("media"))
        .admin(CollectionAdmin::new().components(document! {
            "edit": {
                "Upload": "/collections/CustomUploadField/components/CustomUpload/index.js#CustomUploadRSC",
            },
        }))
        .field(text("alt"))
        .versions(false)
}
