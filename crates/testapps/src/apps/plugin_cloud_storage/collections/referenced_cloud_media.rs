use cargohold::Collection;

pub fn referenced_cloud_media() -> Collection {
    Collection::new("referenced-cloud-media")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .upload(true)
        .versions(true)
}
