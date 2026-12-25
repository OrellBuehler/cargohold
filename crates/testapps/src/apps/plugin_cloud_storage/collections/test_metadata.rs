use cargohold::{Collection, FieldAdmin, Upload, text};

pub fn test_metadata() -> Collection {
    Collection::new("test-metadata")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("bucketName"))
        .field(text("customStorageId"))
        .field(text("objectKey"))
        .field(text("processingStatus"))
        .field(text("storageProvider"))
        .field(
            text("testNote")
                .admin(FieldAdmin::new().description("Test note to identify this upload")),
        )
        .field(text("uploadTimestamp"))
        .field(text("uploadVersion"))
        .upload(Upload::new().admin_thumbnail("thumbnail"))
        .versions(false)
}
