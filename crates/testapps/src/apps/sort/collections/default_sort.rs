use cargohold::{Collection, CollectionAdmin, number, text};

pub fn default_sort_collection() -> Collection {
    Collection::new("default-sort")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .default_sort(["number", "-text"])
        .field(text("text"))
        .field(number("number"))
        .versions(false)
}
