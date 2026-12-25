use cargohold::{Collection, CollectionAdmin, group, point};

pub fn point_fields() -> Collection {
    Collection::new("point-fields")
        .admin(CollectionAdmin::new().use_as_title("point"))
        .field(point("point").label("Location").required())
        .field(point("camelCasePoint"))
        .field(
            point("localized")
                .label("Localized Point")
                .unique()
                .localized(),
        )
        .field(group("group").field(point("point")))
}
