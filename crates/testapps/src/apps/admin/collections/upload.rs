use cargohold::{
    AdminThumbnail, Collection, ImageSize, SharpCollection, SyncFunction, Upload, text,
};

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

pub fn upload_collection_sharp_options() -> SharpCollection {
    SharpCollection::new().variants([ImageSize::new("thumbnail").height(100).width(100)])
}
