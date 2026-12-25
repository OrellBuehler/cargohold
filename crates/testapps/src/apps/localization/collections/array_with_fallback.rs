use cargohold::{Collection, FieldAdmin, array, text};

pub fn array_with_fallback_collection() -> Collection {
    Collection::new("array-with-fallback-fields")
        .field(array("items").localized().required().field(text("text")))
        .field(
            array("itemsReadOnly")
                .localized()
                .admin(FieldAdmin::new().read_only(true))
                .field(text("text").required()),
        )
        .versions(false)
}
