use cargohold::{Collection, CollectionAdmin, CollectionVersions, number, text};

pub fn drafts_collection() -> Collection {
    Collection::new("drafts")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .orderable(true)
        .versions(CollectionVersions::new().drafts(true))
        .field(text("text"))
        .field(number("number"))
        .field(number("number2"))
}
