use cargohold::{Collection, Upload, document};

pub fn admin_upload_file_preview_single() -> Collection {
    Collection::new("admin-upload-file-preview-single")
        .upload(Upload::new().static_dir("media").admin(document! {
            "components": {
                "filePreview": "/collections/AdminUploadFilePreview/components/SingleFilePreview/index.js#SingleFilePreviewRSC",
            },
        }))
        .versions(false)
}

pub fn admin_upload_file_preview_map() -> Collection {
    Collection::new("admin-upload-file-preview-map")
        .upload(Upload::new().static_dir("media").admin(document! {
            "components": {
                "filePreview": {
                    "audio/*": "/collections/AdminUploadFilePreview/components/AudioFilePreview/index.js#AudioFilePreviewRSC",
                    "application/pdf": "/collections/AdminUploadFilePreview/components/PdfFilePreview/index.js#PdfFilePreviewRSC",
                    "video/*": "/collections/FilePreview/components/FilePreview/index.js#FilePreviewComponent",
                },
            },
        }))
        .versions(false)
}
