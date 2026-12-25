use cargohold::{Collection, FieldAdmin, FieldComponents, json};

pub fn on_demand_form() -> Collection {
    Collection::new("OnDemandForm")
        .field(
            json("json").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("./collections/OnDemandForm/Component.js#Component".into()),
                ..FieldComponents::default()
            })),
        )
        .versions(false)
}
