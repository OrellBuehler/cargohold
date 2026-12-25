use cargohold::{Collection, FieldAdmin, Upload, join};

pub fn uploads() -> Collection {
    Collection::new("uploads")
        .field(
            join("relatedPosts", "posts", "upload")
                .admin(FieldAdmin::new().disable_row_types(false)),
        )
        .upload(Upload::new().static_dir("uploads"))
        .versions(false)
}
