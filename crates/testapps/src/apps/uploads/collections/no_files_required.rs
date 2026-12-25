use cargohold::{Collection, Upload, text};

pub fn no_files_required() -> Collection {
    Collection::new("no-files-required")
        .upload(
            Upload::new()
                .static_dir("media")
                .files_required_on_create(false),
        )
        .field(text("title"))
        .versions(false)
}
