use cargohold::{
    Collection, CollectionAdmin, DefaultValue, DefaultValueArgs, Error, FieldAdmin, Result, Value,
    number, tabs, text, unnamed_tab,
};

pub fn custom_id_nested() -> Collection {
    Collection::new("custom-id-nested")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(
            tabs().tab(
                unnamed_tab("Main")
                    .field(
                        number("id")
                            .admin(
                                FieldAdmin::new()
                                    .description("Custom numeric ID nested in an unnamed tab"),
                            )
                            .default_value(DefaultValue::function(id_default_value)),
                    )
                    .field(text("title").required()),
            ),
        )
        .field(text("description"))
        .versions(false)
}

// Not ported yet: fields/collections/CustomIDNested/index.ts:22
//
// () => Math.floor(Math.random() * 1000000)
fn id_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "fields/collections/CustomIDNested/index.ts:22",
    ))
}
