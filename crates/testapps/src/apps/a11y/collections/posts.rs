use cargohold::{
    Block, Collection, CollectionAdmin, CollectionVersions, Component, ConditionArgs, DisabledIn,
    Error, FieldAdmin, FieldComponents, Function, Label, Labels, LivePreview, Position, PreviewUrl,
    Result, Timezone, UrlArgs, array, blocks, checkbox, code, collapsible, date, document, group,
    json, number, point, relationship, rich_text, select, tab, tabs, text, textarea, ui,
    unlabeled_collapsible, unnamed_tab, upload,
};

// Not ported yet: content: editor (lexicalEditor), a11y/collections/Posts/index.ts:200
pub fn posts_collection() -> Collection {
    Collection::new("posts")
        .admin(
            CollectionAdmin::new()
                .default_columns(["title", "accessibilitySelect", "updatedAt"])
                .live_preview(
                    LivePreview::new().url(PreviewUrl::Function(Function::new(posts_url))),
                )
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
            text("conditionalNote").admin(FieldAdmin::new().condition(conditional_note_condition)),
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
        .field(rich_text("content").default_value(json!({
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
        })))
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

// Not ported yet: a11y/collections/Posts/index.ts:21
//
// ({ data }) => `http://localhost:${process.env.PORT || 3000}/preview/${data?.id || ''}`
fn posts_url(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented("a11y/collections/Posts/index.ts:21"))
}

// Not ported yet: a11y/collections/Posts/index.ts:48
//
// (_, siblingData) => Boolean(siblingData.showConditionalNote)
fn conditional_note_condition(_: ConditionArgs) -> bool {
    true
}

// Not ported yet: body: editor (lexicalEditor), a11y/collections/Posts/index.ts:281
fn text_block() -> Block {
    Block::new("textBlock")
        .field(rich_text("body"))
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
