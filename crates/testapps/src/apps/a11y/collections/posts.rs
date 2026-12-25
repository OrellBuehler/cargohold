use std::env;

use cargohold::{
    Block, BlockAdmin, Collection, CollectionAdmin, CollectionVersions, Component, ConditionArgs,
    DisabledIn, FieldAdmin, FieldComponents, Function, Label, Labels, LivePreview, Position,
    PreviewUrl, Timezone, UrlArgs, array, blocks, checkbox, code, collapsible, date, document,
    group,
    js::{Js, Prop},
    json, number, point, relationship, rich_text,
    richtext::{blocks_feature, fixed_toolbar_feature, lexical, table_feature},
    select, tab, tabs, text, textarea, ui, unlabeled_collapsible, unnamed_tab, upload,
};

pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(
            CollectionAdmin::new()
                .default_columns(["title", "accessibilitySelect", "updatedAt"])
                .live_preview(LivePreview::new().url(PreviewUrl::Function(Function::new(
                    |args: UrlArgs| {
                        Some(format!(
                            "http://localhost:{}/preview/{}",
                            env::var("PORT").ok().truthy_or(3000).to_text(),
                            args.data.prop("id").truthy_or("").to_text()
                        ))
                    },
                ))))
                .use_as_title("title"),
        )
        .field(text("title").localized().required())
        .field(
            text("subtitle").admin(
                FieldAdmin::new()
                    .components(FieldComponents {
                        cell: Some("/components/GridCell/index.js#GridCell".into()),
                        ..FieldComponents::default()
                    })
                    .description(
                        "A subtitle field to test focus indicators in the admin UI, helps \
        us detect exiting out of rich text editor properly.",
                    ),
            ),
        )
        .field(checkbox("showConditionalNote"))
        .field(
            text("conditionalNote").admin(FieldAdmin::new().condition(|args: ConditionArgs| {
                args.sibling_data.prop("showConditionalNote").is_truthy()
            })),
        )
        .field(
            select(
                "accessibilitySelect",
                [("one", "Value One"), ("two", "Value Two")],
            )
            .default_value("one")
            .required(),
        )
        .field(
            select(
                "accessibilitySortableSelect",
                [("one", "Value One"), ("two", "Value Two")],
            )
            .admin(FieldAdmin::new().is_sortable(true))
            .default_value(json!(["one", "two"]))
            .has_many(true),
        )
        .field(
            select(
                "accessibilityDisabledSelect",
                [("one", "Value One"), ("two", "Value Two")],
            )
            .admin(FieldAdmin::new().read_only(true))
            .default_value("one"),
        )
        .field(
            text("requiredTags")
                .default_value(json!(["initial"]))
                .has_many(true)
                .required(),
        )
        .field(
            ui("nonSearchableSelect").admin(FieldAdmin::new().components(FieldComponents {
                field: Some("/components/NonSearchableSelect/index.js#NonSearchableSelect".into()),
                ..FieldComponents::default()
            })),
        )
        .field(relationship("relatedPosts", "posts").has_many(true))
        .field(relationship("relatedPost", "posts"))
        .field(relationship("contrastRelationships", "posts").has_many(true))
        .field(
            select(
                "contrastDisabledSelect",
                [("one", "Value One"), ("two", "Value Two")],
            )
            .admin(FieldAdmin::new().read_only(true))
            .default_value(json!(["one", "two"]))
            .has_many(true),
        )
        .field(date("contrastDate").timezone(Timezone::Enabled(true)))
        .field(
            group("contrastGroup")
                .admin(FieldAdmin::new().description("Group description for contrast measurement."))
                .field(text("text")),
        )
        .field(
            tabs()
                .tab(unnamed_tab("Contrast first tab").field(text("contrastFirst")))
                .tab(unnamed_tab("Contrast second tab").field(text("contrastSecond"))),
        )
        .field(
            upload("contrastUpload", "media")
                .admin(FieldAdmin::new().description("Choose a media file for this post.")),
        )
        .field(
            group("contrastSEO")
                .field(
                    text("title")
                        .admin(FieldAdmin::new().components(FieldComponents {
                            field: Some(Component::with_props(
                                "@payloadcms/plugin-seo/client#MetaTitleComponent",
                                document! { "hasGenerateTitleFn": false },
                            )),
                            ..FieldComponents::default()
                        }))
                        .localized(),
                )
                .field(
                    textarea("description")
                        .admin(FieldAdmin::new().components(FieldComponents {
                            field: Some(Component::with_props(
                                "@payloadcms/plugin-seo/client#MetaDescriptionComponent",
                                document! { "hasGenerateDescriptionFn": false },
                            )),
                            ..FieldComponents::default()
                        }))
                        .localized(),
                )
                .label("Contrast SEO"),
        )
        .field(
            select("status", [("draft", "Draft"), ("published", "Published")])
                .admin(FieldAdmin::new().position(Position::Sidebar))
                .default_value("draft"),
        )
        .field(date("publishedOn"))
        .field(
            rich_text("content")
                .default_value(json!({
                    "root": {
                        "type": "root",
                        "children": [
                            {
                                "type": "block",
                                "fields": { "blockType": "callout", "text": "First callout" },
                                "format": "",
                                "version": 2,
                            },
                            {
                                "type": "block",
                                "fields": { "blockType": "callout", "text": "Second callout" },
                                "format": "",
                                "version": 2,
                            },
                            {
                                "type": "paragraph",
                                "children": [],
                                "direction": null,
                                "format": "",
                                "indent": 0,
                                "version": 1,
                            },
                        ],
                        "direction": null,
                        "format": "",
                        "indent": 0,
                        "version": 1,
                    },
                }))
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.extend([
                        fixed_toolbar_feature().into(),
                        table_feature(),
                        blocks_feature()
                            .block(callout())
                            .block(nested_rich_text())
                            .block(no_handle())
                            .block(keyboard_fields())
                            .into(),
                    ]);
                    features
                })),
        )
        .field(array("items").field(text("label")).field(date("date")))
        .field(blocks("layout").block(text_block()).block(image_block()))
        .field(collapsible("Publishing details").field(text("publishingNote")))
        .field(
            array("customLabelRows")
                .admin(FieldAdmin::new().components(FieldComponents {
                    row_label: Some(
                        "/components/AccessibleRowLabel/index.js#AccessibleRowLabel".into(),
                    ),
                    ..FieldComponents::default()
                }))
                .field(text("label")),
        )
        .field(
            unlabeled_collapsible()
                .admin(FieldAdmin::new().components(FieldComponents {
                    label: Some(
                        "/components/CustomCollapsibleLabel/index.js#CustomCollapsibleLabel".into(),
                    ),
                    ..FieldComponents::default()
                }))
                .field(text("customLabelNote")),
        )
        .field(
            relationship("_h_payload-folders", "payload-folders")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui#NullField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .custom(document! { "hierarchy": { "injectHeaderButton": true } })
                .has_many(false)
                .index()
                .label("Folder"),
        )
        .field(
            relationship("readOnlyHierarchy", "payload-folders")
                .admin(
                    FieldAdmin::new()
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui/rsc#HierarchyField".into()),
                            ..FieldComponents::default()
                        })
                        .read_only(true),
                )
                .has_many(true),
        )
        .field(upload("featuredImage", "media"))
        .field(number("quantity").default_value(10))
        .field(point("location"))
        .field(json("settings"))
        .field(code("source"))
        .field(
            json("readOnlySettings")
                .admin(FieldAdmin::new().read_only(true))
                .default_value(json!({ "enabled": true })),
        )
        .field(
            code("readOnlySource")
                .admin(FieldAdmin::new().read_only(true))
                .default_value("const enabled = true;"),
        )
        .field(
            json("unlabelledSettings")
                .admin(FieldAdmin::new().disabled(DisabledIn {
                    bulk_edit: Some(true),
                    column: Some(true),
                    filter: Some(true),
                    group_by: Some(true),
                    ..DisabledIn::default()
                }))
                .without_label(),
        )
        .field(
            code("unlabelledSource")
                .admin(FieldAdmin::new().disabled(DisabledIn {
                    bulk_edit: Some(true),
                    column: Some(true),
                    filter: Some(true),
                    group_by: Some(true),
                    ..DisabledIn::default()
                }))
                .without_label(),
        )
        .field(
            tabs()
                .tab(
                    tab("tabDetails")
                        .field(text("note"))
                        .label(Label::languages([("en", "Post details")])),
                )
                .tab(unnamed_tab("Post summary").field(text("tabSummary"))),
        )
        .llm_instructions("Use descriptive post titles.")
        .trash(true)
        .versions(CollectionVersions::new().drafts(true).max_per_doc(10))
}

fn callout() -> Block {
    Block::new("callout").field(text("text"))
}

fn nested_rich_text() -> Block {
    Block::new("nestedRichText").field(rich_text("body").editor(lexical().features_with(|args| {
        let mut features = args.default_features;
        features.extend([
            fixed_toolbar_feature().into(),
            blocks_feature().block(callout()).into(),
        ]);
        features
    })))
}

fn no_handle() -> Block {
    Block::new("noHandle")
        .admin(BlockAdmin::new().components([(
            "Block".to_string(),
            Component::from("/components/NoDragHandleBlock/index.js#NoDragHandleBlock"),
        )]))
        .labels(Labels::new("No handle block", "No handle blocks"))
}

fn keyboard_fields() -> Block {
    Block::new("keyboardFields")
        .field(
            text("tags")
                .has_many(true)
                .default_value(json!(["initial"])),
        )
        .field(
            select("selection", [("one", "Value One"), ("two", "Value Two")]).default_value("one"),
        )
        .labels(Labels::new("Keyboard fields", "Keyboard fields"))
}

fn text_block() -> Block {
    Block::new("textBlock")
        .field(rich_text("body").editor(lexical().features_with(|args| {
            let mut features = args.default_features;
            features.push(fixed_toolbar_feature().into());
            features
        })))
        .field(text("text"))
        .field(
            date("date").admin(
                FieldAdmin::new().date(
                    document! { "overrides": { "excludeDates": ["2026-09-14T12:00:00.000Z"] } },
                ),
            ),
        )
        .labels(Labels::new("Text block", "Text blocks"))
}

fn image_block() -> Block {
    Block::new("imageBlock")
        .field(text("alt"))
        .labels(Labels::new("Image block", "Image blocks"))
}
