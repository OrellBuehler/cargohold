use cargohold::{Collection, CollectionAdmin, group, number, text};

pub fn localized_collection() -> Collection {
    Collection::new("localized")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .field(text("text").localized())
        .field(number("number").localized())
        .field(number("number2"))
        .field(
            group("group")
                .field(text("text"))
                .field(number("number").localized()),
        )
        .versions(false)
}
