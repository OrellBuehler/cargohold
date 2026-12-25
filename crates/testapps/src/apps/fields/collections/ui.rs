use cargohold::{Collection, CollectionAdmin, FieldAdmin, FieldComponents, document, text, ui};

pub fn ui_fields() -> Collection {
    Collection::new("ui-fields")
        .admin(
            CollectionAdmin::new()
                .use_as_title("text")
                .custom(document! { "new-value": "client available" }),
        )
        .custom(document! { "new-server-value": "only available on server" })
        .default_sort("id")
        .field(text("text").required())
        .field(
            ui("uiCustomClient")
                .admin(
                    FieldAdmin::new()
                        .components(FieldComponents {
                            field: Some("/collections/UI/UICustomClient.js#UICustomClient".into()),
                            ..FieldComponents::default()
                        })
                        .custom(document! { "customValue": "client-side-configuration" }),
                )
                .custom(document! { "server": { "serverOnly": "string" } }),
        )
        .field(
            ui("uiCustomServerCell").admin(FieldAdmin::new().components(FieldComponents {
                cell: Some("/collections/UI/UICustomServerCell.js#UICustomServerCell".into()),
                ..FieldComponents::default()
            })),
        )
        .versions(false)
}
