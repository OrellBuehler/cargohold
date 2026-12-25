use cargohold::{Collection, Upload, checkbox, text};

pub fn hook_variant_media() -> Collection {
    Collection::new("hook-variant-media")
        .field(text("posterBehaviour"))
        .field(text("blurBehaviour"))
        .field(checkbox("hasStageOwner"))
        .field(text("imageStageBehaviour"))
        .field(checkbox("stampSvg"))
        .upload(
            Upload::new()
                .mime_types(["image/*", "video/*"])
                .static_dir("media"),
        )
        .versions(false)
}
