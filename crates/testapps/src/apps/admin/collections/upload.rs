use cargohold::{AdminThumbnail, Collection, SyncFunction, Upload, text};

pub fn upload_collection() -> Collection {
    Collection::new("uploads")
        .field(text("title"))
        .upload(
            Upload::new().admin_thumbnail(AdminThumbnail::Function(SyncFunction::new(|_| {
                Some("https://raw.githubusercontent.com/payloadcms/website/refs/heads/main/public/images/universal-truth.jpg".to_string())
            }))),
        )
        .versions(false)
}
