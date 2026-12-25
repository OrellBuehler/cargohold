use cargohold::{Collection, FieldAdmin, FieldComponents, json, rich_text};

// Not ported yet: hidden_anchor: editor (lexicalEditor), lexical/collections/OnDemandOutsideForm/index.ts:20
pub fn on_demand_outside_form() -> Collection {
    Collection::new("OnDemandOutsideForm")
        .field(
            json("json").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("./collections/OnDemandOutsideForm/Component.js#Component".into()),
                ..FieldComponents::default()
            })),
        )
        .field(rich_text("hiddenAnchor").admin(FieldAdmin::new().hidden(true)))
        .versions(false)
}
