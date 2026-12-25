use cargohold::{Collection, CollectionVersions, array, select};

pub fn nested_array_select() -> Collection {
    Collection::new("nested-array-select")
        .field(array("outer").field(
            array("inner").field(select("days", ["monday", "tuesday", "wednesday"]).has_many(true)),
        ))
        .versions(CollectionVersions::new().drafts(true))
}
