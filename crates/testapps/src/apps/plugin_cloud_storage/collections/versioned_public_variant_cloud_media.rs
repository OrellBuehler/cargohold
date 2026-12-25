use cargohold::Collection;

pub fn versioned_public_variant_cloud_media() -> Collection {
    Collection::new("versioned-public-variant-cloud-media")
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .upload(true)
        .versions(true)
}
