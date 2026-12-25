use cargohold::{Collection, number, text};

pub fn non_unique_sort_collection() -> Collection {
    Collection::new("non-unique-sort")
        .field(text("title"))
        .field(number("order"))
        .versions(false)
}
