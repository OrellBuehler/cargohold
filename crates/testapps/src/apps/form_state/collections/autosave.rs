use cargohold::{
    Autosave, Block, Collection, CollectionAdmin, CollectionVersions, ConditionArgs, Drafts, Field,
    FieldAdmin, FieldComponents, FieldHookArgs, Value, blocks, checkbox,
    js::{Js, Prop},
    radio, select, slug, text, ui,
};

pub fn autosave_posts_collection() -> Collection {
    Collection::new("autosave-posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(title())
        .field(computed_title())
        .field(type_field())
        .field(size())
        .field(url())
        .field(programmatic_value())
        .field(content())
        .field(blocks_field())
        .field(non_dirty_field_updater())
        .field(document_info_data())
        .field(restricted_value())
        .field(show_conditional_field())
        .field(conditional_field())
        .versions(
            CollectionVersions::new().drafts(Drafts::new().autosave(Autosave {
                interval: Some(100),
                ..Autosave::default()
            })),
        )
}

fn title() -> Field {
    text("title").into()
}

fn computed_title() -> Field {
    text("computedTitle")
        .admin(
            FieldAdmin::new()
                .description("Edits are replaced by a server-computed value after autosave.")
                .read_only(true),
        )
        .before_change(|args: FieldHookArgs| args.data.prop("title").cloned())
        .into()
}

fn type_field() -> Field {
    radio("type", ["internal", "custom"])
        .default_value("internal")
        .into()
}

fn size() -> Field {
    select("size", [("small", "Small"), ("large", "Large")])
        .default_value("small")
        .into()
}

fn url() -> Field {
    text("url")
        .admin(
            FieldAdmin::new()
                .condition(|args: ConditionArgs| args.sibling_data.prop("type").is("custom")),
        )
        .into()
}

fn programmatic_value() -> Field {
    text("programmaticValue").into()
}

fn content() -> Field {
    text("content").into()
}

fn blocks_field() -> Field {
    blocks("blocks")
        .block(text_block())
        .before_change(|args: FieldHookArgs| {
            if args.value.is_array() {
                args.value.list().map(|items| {
                    items
                        .iter()
                        .filter(|block| !block.prop("text").is("Remove on server"))
                        .cloned()
                        .collect::<Value>()
                })
            } else {
                args.value
            }
        })
        .into()
}

fn text_block() -> Block {
    Block::new("text").field(text("text"))
}

fn non_dirty_field_updater() -> Field {
    ui("nonDirtyFieldUpdater")
        .admin(FieldAdmin::new().components(FieldComponents {
            field: Some(
                "./collections/Autosave/NonDirtyFieldUpdater.js#NonDirtyFieldUpdater".into(),
            ),
            ..FieldComponents::default()
        }))
        .into()
}

fn document_info_data() -> Field {
    ui("documentInfoData")
        .admin(FieldAdmin::new().components(FieldComponents {
            field: Some("./collections/Autosave/DocumentInfoData.js#DocumentInfoData".into()),
            ..FieldComponents::default()
        }))
        .into()
}

fn restricted_value() -> Field {
    text("restrictedValue").create_access(|_| false).into()
}

fn show_conditional_field() -> Field {
    checkbox("showConditionalField").into()
}

fn conditional_field() -> Field {
    text("conditionalField")
        .admin(
            FieldAdmin::new()
                .condition(|args: ConditionArgs| args.data.prop("showConditionalField").is(true)),
        )
        .into()
}

pub fn draft_posts_collection() -> Collection {
    Collection::new("draft-posts")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(title())
        .field(computed_title())
        .field(type_field())
        .field(size())
        .field(url())
        .field(programmatic_value())
        .field(content())
        .field(blocks_field())
        .field(non_dirty_field_updater())
        .field(document_info_data())
        .field(restricted_value())
        .field(show_conditional_field())
        .field(conditional_field())
        .field(slug("slug").optional().use_as_slug("title"))
        .versions(CollectionVersions::new().drafts(true))
}
