use cargohold::{
    Collection, FieldAdmin, FieldComponents, json, rich_text,
    richtext::{lexical, table_feature},
};

pub fn on_demand_outside_form() -> Collection {
    Collection::new("OnDemandOutsideForm")
        .field(
            json("json").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("./collections/OnDemandOutsideForm/Component.js#Component".into()),
                ..FieldComponents::default()
            })),
        )
        .field(
            rich_text("hiddenAnchor")
                .editor(lexical().features_with(|args| {
                    let mut features = args.root_features;
                    features.push(table_feature());
                    features
                }))
                .admin(FieldAdmin::new().hidden(true)),
        )
        .versions(false)
}
