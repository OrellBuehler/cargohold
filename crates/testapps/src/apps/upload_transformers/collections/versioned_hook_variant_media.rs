use cargohold::{Collection, Upload, text};

pub fn versioned_hook_variant_media() -> Collection {
    Collection::new("versioned-hook-variant-media")
        .field(text("posterBehaviour"))
        .upload(
            Upload::new()
                .mime_types(["image/svg+xml", "video/*"])
                .static_dir("media"),
        )
        .versions(true)
}
