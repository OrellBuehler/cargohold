use cargohold::{AfterChangeArgs, Collection, Document, Upload};

fn store_variant_files(_: AfterChangeArgs) -> Option<Document> {
    None
}

pub fn no_local_storage_hook_variant_media() -> Collection {
    Collection::new("no-local-storage-hook-variant-media")
        .after_change(store_variant_files)
        .upload(
            Upload::new()
                .disable_local_storage(true)
                .mime_types(["video/*"]),
        )
        .versions(false)
}
