use cargohold::{Collection, text, upload};

pub fn relation_to_no_files_required() -> Collection {
    Collection::new("relation-to-no-files-required")
        .field(text("title"))
        .field(upload("uploadField", "no-files-required"))
        .versions(false)
}
