use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, DisabledIn, FieldAdmin, FieldComponents,
    Label, Labels, Pagination, Position, document, group, json, number, radio, relationship,
    rich_text,
    richtext::{fixed_toolbar_feature, lexical, relationship_feature},
    row, select, tab, tabs, text, ui, unnamed_group, unnamed_tab, upload,
};

pub fn posts() -> Collection {
    Collection::new("posts")
        .admin(
            CollectionAdmin::new()
                .default_columns([
                    "id",
                    "number",
                    "title",
                    "description",
                    "demoUIField",
                    "disableListColumnTextInRow",
                    "someGroup.disableListColumnTextInGroup",
                ])
                .description("This is a custom collection description.")
                .group("One")
                .list_searchable_fields(["id", "title", "description", "number"])
                .components(document! {
                    "beforeListTable": [
                        "/components/ResetColumns/index.js#ResetDefaultColumnsButton",
                        {
                            "path": "/components/Banner/index.js#Banner",
                            "clientProps": { "message": "BeforeListTable custom component" },
                        },
                    ],
                    "Description": { "path": "/components/ViewDescription/index.js#ViewDescription" },
                    "afterListTable": [
                        {
                            "path": "/components/Banner/index.js#Banner",
                            "clientProps": { "message": "AfterListTable custom component" },
                        },
                    ],
                    "listMenuItems": [
                        {
                            "path": "/components/ListMenuItems/index.js#ListMenuItemsExample",
                        },
                    ],
                    "afterList": [
                        {
                            "path": "/components/Banner/index.js#Banner",
                            "clientProps": { "message": "AfterList custom component" },
                        },
                    ],
                    "beforeList": [
                        {
                            "path": "/components/Banner/index.js#Banner",
                            "clientProps": { "message": "BeforeList custom component" },
                        },
                    ],
                    "edit": {
                        "beforeDocumentControls": [
                            "/components/BeforeDocumentControls/CustomDraftButton/index.js#CustomDraftButton",
                            "/components/BeforeDocumentControls/CustomSaveButton/index.js#CustomSaveButton",
                        ],
                    },
                })
                .pagination(Pagination {
                    default_limit: 5,
                    limits: vec![5, 10, 15],
                })
                .meta(document! {
                    "description": "This is a custom meta description for posts",
                    "openGraph": {
                        "description": "This is a custom OG description for posts",
                        "title": "This is a custom OG title for posts",
                    },
                })
                .preview(|_| "https://payloadcms.com")
                .use_as_title("title"),
        )
        .field(
            tabs()
                .tab(
                    unnamed_tab("Tab 1")
                        .field(text("title"))
                        .field(text("description"))
                        .field(number("number"))
                        .field(
                            rich_text("richText").editor(
                                lexical()
                                    .feature(fixed_toolbar_feature())
                                    .feature(relationship_feature()),
                            ),
                        )
                        .field(
                            ui("demoUIField")
                                .admin(FieldAdmin::new().components(FieldComponents {
                                    cell: Some("/components/DemoUIField/Cell.js#DemoUIFieldCell".into()),
                                    field: Some("/components/DemoUIField/Field.js#DemoUIField".into()),
                                    ..FieldComponents::default()
                                }))
                                .label("Demo UI Field"),
                        )
                        .admin(FieldAdmin::new().description("Custom Tab Admin Description")),
                )
                .tab(unnamed_tab("Tab 2").admin(FieldAdmin::new().description(Label::new(|_| "t:Custom Tab Admin Description".into())))),
        )
        .field(text("someTextField"))
        .field(group("namedGroup").field(text("someTextField")))
        .field(
            unnamed_group()
                .label("Unnamed group")
                .field(text("textFieldInUnnamedGroup")),
        )
        .field(
            group("groupWithCustomCell")
                .admin(FieldAdmin::new().components(FieldComponents {
                    cell: Some("/components/CustomGroupCell/index.js#CustomGroupCell".into()),
                    ..FieldComponents::default()
                }))
                .field(text("nestedTextFieldInGroupWithCustomCell")),
        )
        .field(
            tabs()
                .tab(tab("namedTab").field(text("nestedTextFieldInNamedTab")))
                .tab(unnamed_tab("unnamedTab").field(text("nestedTextFieldInUnnamedTab"))),
        )
        .field(relationship("relationship", "posts").admin(FieldAdmin::new().position(Position::Sidebar)))
        .field(relationship("users", "users").admin(FieldAdmin::new().position(Position::Sidebar)))
        .field(
            text("customCell").admin(FieldAdmin::new().components(FieldComponents {
                cell: Some("/components/CustomCell/index.js#CustomCell".into()),
                ..FieldComponents::default()
            })),
        )
        .field(upload("upload", "uploads"))
        .field(text("hiddenField").hidden())
        .field(text("adminHiddenField").admin(FieldAdmin::new().hidden(true)))
        .field(
            text("disableListColumnText").admin(FieldAdmin::new().disabled(DisabledIn {
                column: Some(true),
                ..DisabledIn::default()
            })),
        )
        .field(
            text("disableListFilterText").admin(FieldAdmin::new().disabled(DisabledIn {
                filter: Some(true),
                ..DisabledIn::default()
            })),
        )
        .field(
            text("sidebarField").update_access(|_| false).admin(
                FieldAdmin::new()
                    .description(
                        "This is a very long description that takes many characters to \
        complete and hopefully will wrap instead of push the sidebar \
        open, lorem ipsum dolor sit amet consectetur adipisicing elit. \
        Quisquam, voluptatum voluptates. Quisquam, voluptatum voluptates.",
                    )
                    .position(Position::Sidebar),
            ),
        )
        .field(radio("wavelengths", [("fm", "FM"), ("am", "AM")]).default_value("fm"))
        .field(
            select(
                "selectField",
                [("option1", "Option 1"), ("option2", "Option 2")],
            )
            .has_many(true)
            .default_value(json!(["option1", "option2"])),
        )
        .field(text("file"))
        .field(text("noReadAccessField").read_access(|_| false))
        .field(row().field(
            text("disableListColumnTextInRow").admin(FieldAdmin::new().disabled(DisabledIn {
                column: Some(true),
                ..DisabledIn::default()
            })),
        ))
        .field(group("someGroup").field(
            text("disableListColumnTextInGroup").admin(FieldAdmin::new().disabled(DisabledIn {
                column: Some(true),
                ..DisabledIn::default()
            })),
        ))
        .labels(Labels::new("Post", "Posts"))
        .versions(CollectionVersions::new().drafts(true))
}
