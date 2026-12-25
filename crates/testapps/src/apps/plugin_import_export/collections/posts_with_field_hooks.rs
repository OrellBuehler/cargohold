use cargohold::{
    Block, Collection, CollectionAdmin, Field, array, blocks, collapsible, document, group, number,
    row, tab, tabs, text,
};

// Not ported yet: email: a function in data, plugin-import-export/collections/PostsWithFieldHooks.ts:12
fn email_field_with_hooks() -> Field {
    text("email")
        .custom(document! {
            "plugin-import-export": {
                "hooks": {
                    "beforeExport": { "$function": true },
                    "beforeImport": { "$function": true },
                },
            },
        })
        .into()
}

// Not ported yet: custom_export: a function in data, plugin-import-export/collections/PostsWithFieldHooks.ts:42
// Not ported yet: custom_import: a function in data, plugin-import-export/collections/PostsWithFieldHooks.ts:57
// Not ported yet: deep_field: a function in data, plugin-import-export/collections/PostsWithFieldHooks.ts:84
// Not ported yet: note: a function in data, plugin-import-export/collections/PostsWithFieldHooks.ts:108
// Not ported yet: may_crash: a function in data, plugin-import-export/collections/PostsWithFieldHooks.ts:153
// Not ported yet: row_field: a function in data, plugin-import-export/collections/PostsWithFieldHooks.ts:178
// Not ported yet: collapsible_field: a function in data, plugin-import-export/collections/PostsWithFieldHooks.ts:199
// Not ported yet: slug_from_title: a function in data, plugin-import-export/collections/PostsWithFieldHooks.ts:222
// Not ported yet: sibling_echo: a function in data, plugin-import-export/collections/PostsWithFieldHooks.ts:242
pub fn posts_with_field_hooks() -> Collection {
    Collection::new("posts-with-field-hooks")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(text("secret"))
        .field(number("count"))
        .field(
            text("customExport")
                .custom(document! {
                    "plugin-import-export": { "hooks": { "beforeExport": { "$function": true } } },
                })
                .default_value("raw value"),
        )
        .field(text("customImport").custom(document! {
            "plugin-import-export": { "hooks": { "beforeImport": { "$function": true } } },
        }))
        .field(email_field_with_hooks())
        .field(
            group("group").field(
                tabs().tab(
                    tab("namedTab").field(
                        text("deepField")
                            .custom(document! {
                                "plugin-import-export": { "hooks": { "beforeExport": { "$function": true } } },
                            })
                            .default_value("deep value"),
                    ),
                ),
            ),
        )
        .field(array("items").field(text("note").custom(document! {
            "plugin-import-export": {
                "hooks": {
                    "beforeExport": { "$function": true },
                    "beforeImport": { "$function": true },
                },
            },
        })))
        .field(blocks("content").block(text_block()))
        .field(text("mayCrash").custom(document! {
            "plugin-import-export": {
                "hooks": {
                    "beforeExport": { "$function": true },
                    "beforeImport": { "$function": true },
                },
            },
        }))
        .field(row().field(text("rowField").custom(document! {
            "plugin-import-export": {
                "hooks": {
                    "beforeExport": { "$function": true },
                    "beforeImport": { "$function": true },
                },
            },
        })))
        .field(
            collapsible("Collapsible Section").field(text("collapsibleField").custom(document! {
                "plugin-import-export": {
                    "hooks": {
                        "beforeExport": { "$function": true },
                        "beforeImport": { "$function": true },
                    },
                },
            })),
        )
        .field(
            group("metadata")
                .field(text("slugFromTitle").custom(document! {
                    "plugin-import-export": { "hooks": { "beforeImport": { "$function": true } } },
                }))
                .field(text("siblingEcho").custom(document! {
                    "plugin-import-export": { "hooks": { "beforeImport": { "$function": true } } },
                })),
        )
        .versions(false)
}

// Not ported yet: body: a function in data, plugin-import-export/collections/PostsWithFieldHooks.ts:133
fn text_block() -> Block {
    Block::new("textBlock").field(text("body").custom(document! {
        "plugin-import-export": {
            "hooks": {
                "beforeExport": { "$function": true },
                "beforeImport": { "$function": true },
            },
        },
    }))
}
