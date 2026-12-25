use cargohold::Collection;

pub fn versioned_s3_media() -> Collection {
    Collection::new("versioned-s3-media")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .upload(true)
        .versions(true)
}
