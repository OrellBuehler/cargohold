use cargohold::{Collection, Upload, document};

pub fn file_preview_collection() -> Collection {
    Collection::new("file-preview")
        .upload(Upload::new().static_dir("media").admin(document! {
            "components": {
                "filePreview": "/collections/FilePreview/components/FilePreview/index.js#FilePreviewComponent",
            },
        }))
        .versions(false)
}
