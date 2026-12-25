use std::hash::{BuildHasher, Hasher, RandomState};

use cargohold::{
    Collection, CollectionAdmin, DefaultValue, DefaultValueArgs, FieldAdmin, number, tabs, text,
    unnamed_tab,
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

fn id_default_value(_: DefaultValueArgs) -> i64 {
    let random = RandomState::new().build_hasher().finish() % 1_000_000;
    random as i64
}
