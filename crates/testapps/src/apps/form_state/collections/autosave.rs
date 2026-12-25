use cargohold::{
    Autosave, Block, Collection, CollectionAdmin, CollectionVersions, ConditionArgs, Drafts, Error,
    Field, FieldAdmin, FieldComponents, FieldHookArgs, FieldHookOutput, Result, blocks, checkbox,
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
        .before_change(computed_title_before_change)
        .into()
}

// Not ported yet: form-state/collections/Autosave/index.tsx:25
//
// ({ data }) => data?.title
fn computed_title_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "form-state/collections/Autosave/index.tsx:25",
    ))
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
        .admin(FieldAdmin::new().condition(url_condition))
        .into()
}

// Not ported yet: form-state/collections/Autosave/index.tsx:47
//
// (_, siblingData) => siblingData?.type === 'custom'
fn url_condition(_: ConditionArgs) -> bool {
    true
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
        .before_change(blocks_before_change)
        .into()
}

fn text_block() -> Block {
    Block::new("text").field(text("text"))
}

// Not ported yet: form-state/collections/Autosave/index.tsx:66
//
// ({ value }) =>
// Array.isArray(value)
//   ? value.filter((block) => block.text !== 'Remove on server')
//   : value
fn blocks_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "form-state/collections/Autosave/index.tsx:66",
    ))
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
        .admin(FieldAdmin::new().condition(conditional_field_condition))
        .into()
}

// Not ported yet: form-state/collections/Autosave/index.tsx:106
//
// (data) => data?.showConditionalField === true
fn conditional_field_condition(_: ConditionArgs) -> bool {
    true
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
        .field(slug("slug").use_as_slug("title"))
        .versions(CollectionVersions::new().drafts(true))
}
