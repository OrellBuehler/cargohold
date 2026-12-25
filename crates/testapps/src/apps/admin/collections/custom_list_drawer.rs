use cargohold::{Collection, FieldAdmin, FieldComponents, ui};

pub fn custom_list_drawer() -> Collection {
    Collection::new("custom-list-drawer")
        .field(
            ui("customListDrawer").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("/collections/CustomListDrawer/Component.js#CustomListDrawer".into()),
                ..FieldComponents::default()
            })),
        )
        .versions(false)
}
