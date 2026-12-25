use cargohold::Collection;

pub fn versioned_converted_cloud_media() -> Collection {
    Collection::new("versioned-converted-cloud-media")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .upload(true)
        .versions(true)
}
