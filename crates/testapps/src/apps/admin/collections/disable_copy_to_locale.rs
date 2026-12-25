use cargohold::{Collection, CollectionAdmin, text};

pub fn disable_copy_to_locale() -> Collection {
    Collection::new("disable-copy-to-locale")
        .admin(CollectionAdmin::new().disable_copy_to_locale(true))
        .field(text("title"))
        .versions(false)
}
