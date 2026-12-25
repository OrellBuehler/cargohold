use cargohold::{Collection, Upload};

pub fn media_with_always_insert_fields() -> Collection {
    Collection::new("media-with-always-insert-fields")
        .upload(Upload::new().disable_local_storage(false))
        .versions(false)
}
