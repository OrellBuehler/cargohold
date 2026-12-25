use cargohold::{Collection, array, tabs, text, unnamed_tab};

pub fn array_collection() -> Collection {
    Collection::new("array-fields")
        .field(
            array("items")
                .field(text("text"))
                .field(
                    tabs()
                        .tab(unnamed_tab("Nested").field(array("nestedItems").field(text("text")))),
                )
                .localized(),
        )
        .versions(false)
}
