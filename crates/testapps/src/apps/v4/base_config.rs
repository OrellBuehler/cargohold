use cargohold::{
    AdminAccessArgs, Auth, Autosave, Block, BlockAdmin, Collection, CollectionAdmin,
    CollectionSpecific, CollectionVersions, Component, Drafts, Field, FieldAdmin, FieldComponents,
    Hierarchy, HierarchyAdmin, Labels, Position, Timezone, array, blocks, checkbox, code,
    collapsible, date, document, email, group, join,
    js::{Js, Prop},
    json, number, point, radio, relationship, rich_text,
    richtext::{
        blocks_feature, fixed_toolbar_feature, lexical, link_feature, table_feature, upload_feature,
    },
    row, select, slug, tabs, text, textarea, unnamed_group, unnamed_tab, upload,
};

use crate::apps::v4::collections::{blocks as collections_blocks, drawers::blocks, talks};

fn users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("name").group("Auth"))
        .auth(Auth::new().use_api_key(true))
        .admin_access(|args: AdminAccessArgs| {
            args.req.user.is_some()
                && args.req.user.has("roles")
                && args.req.user.prop("roles").includes("admin")
        })
        .field(text("name"))
        .field(
            select("roles", [("admin", "Admin"), ("user", "User")])
                .has_many(true)
                .default_value(json!(["user"])),
        )
        .versions(false)
}

fn doc_controls() -> Collection {
    Collection::new("doc-controls")
        .admin(
            CollectionAdmin::new()
                .preview(|_| "/preview")
                .use_as_title("title")
                .group("Elements"),
        )
        .trash(true)
        .versions(CollectionVersions::new().drafts(Drafts::new().schedule_publish(true)))
        .field(text("title").required())
        .field(textarea("content"))
        .field(text("test").admin(FieldAdmin::new().position(Position::Sidebar)))
        .field(
            relationship("_h_folders", "folders")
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
}

fn inline_cta() -> Block {
    Block::new("inline-cta")
        .field(text("label").required())
        .field(text("url"))
}

fn drawers() -> Collection {
    Collection::new("drawers")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group("Elements"),
        )
        .field(text("title").required())
        .field(relationship("child", "drawers").admin(
            FieldAdmin::new().description("Open or create a related doc to nest another drawer."),
        ))
        .field(
            relationship("relatedText", "text-fields").admin(
                FieldAdmin::new()
                    .appearance("drawer")
                    .description("Opens a text-fields doc — different content in the drawer."),
            ),
        )
        .field(relationship("relatedRelationship", "relationship-fields"))
        .field(
            blocks("blocks")
                .admin(FieldAdmin::new().description("Add a block to open the blocks drawer."))
                .blocks(blocks::drawer_blocks()),
        )
        .field(
            rich_text("content")
                .admin(FieldAdmin::new().description(
                    "Use the link and inline block toolbar items to open their drawers.",
                ))
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.extend([
                        link_feature()
                            .fields(|args| {
                                let mut fields = args.default_fields;
                                fields.push(
                                    select("rel", ["noopener", "noreferrer", "nofollow"])
                                        .has_many(true)
                                        .into(),
                                );
                                fields
                            })
                            .into(),
                        blocks_feature().inline_block(inline_cta()).into(),
                    ]);
                    features
                })),
        )
        .field(
            select("status", ["draft", "published"])
                .admin(FieldAdmin::new().position(Position::Sidebar)),
        )
        .field(date("publishedAt").admin(FieldAdmin::new().position(Position::Sidebar)))
}

fn orderable() -> Collection {
    Collection::new("orderable")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group("Elements"),
        )
        .orderable(true)
        .field(text("title").required())
        .field(select(
            "priority",
            [("high", "High"), ("medium", "Medium"), ("low", "Low")],
        ))
        .versions(false)
}

fn search_bar_test() -> Collection {
    Collection::new("search-bar-test")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group_by(true)
                .list_searchable_fields(["title", "description"])
                .components(document! { "afterList": ["./collections/SearchBarTest/AfterList.js#AfterList"] })
                .group("Elements"),
        )
        .enable_query_presets(true)
        .field(text("title").required())
        .field(textarea("description"))
        .field(select(
            "category",
            [
                ("news", "News"),
                ("blog", "Blog"),
                ("tutorial", "Tutorial"),
                ("docs", "Documentation"),
            ],
        ))
        .field(
            select(
                "status",
                [
                    ("draft", "Draft"),
                    ("published", "Published"),
                    ("archived", "Archived"),
                ],
            )
            .default_value("draft"),
        )
        .field(number("priority"))
        .versions(false)
}

fn talks_fields() -> Vec<Field> {
    vec![text("caption").into()]
}

fn callout() -> Block {
    Block::new("callout")
        .field(select("style", ["info", "warning", "success", "error"]).default_value("info"))
        .field(textarea("body").required())
}

fn kbd() -> Block {
    Block::new("kbd").field(text("keys").required())
}

fn overview() -> Field {
    unnamed_tab("Overview")
        .description("The headline content for this talk.")
        .field(
            text("title")
                .admin(FieldAdmin::new().description("Public-facing title of the talk."))
                .required(),
        )
        .field(
            text("slug")
                .admin(FieldAdmin::new().description("URL slug — leave blank to auto-generate.")),
        )
        .field(
            textarea("shortDescription")
                .admin(FieldAdmin::new().description("One-paragraph teaser shown in listings.")),
        )
        .field(
            rich_text("abstract").editor(lexical().features_with(|args| {
                let mut features = args.default_features;
                features.extend([
                    fixed_toolbar_feature().into(),
                    upload_feature()
                        .collection("uploads", talks_fields())
                        .into(),
                    blocks_feature().block(callout()).inline_block(kbd()).into(),
                ]);
                features
            })),
        )
        .field(
            row()
                .field(
                    select(
                        "track",
                        [
                            ("frontend", "Frontend"),
                            ("backend", "Backend"),
                            ("devops", "DevOps"),
                            ("design", "Design"),
                            ("ai-ml", "AI / ML"),
                            ("workshop", "Workshop"),
                        ],
                    )
                    .default_value("frontend"),
                )
                .field(
                    number("durationMinutes")
                        .admin(FieldAdmin::new().description("Total runtime in minutes."))
                        .default_value(30)
                        .max(240)
                        .min(5),
                ),
        )
        .field(
            radio(
                "difficultyLevel",
                [
                    ("beginner", "Beginner"),
                    ("intermediate", "Intermediate"),
                    ("advanced", "Advanced"),
                ],
            )
            .default_value("beginner"),
        )
        .field(
            select(
                "languages",
                [
                    ("en", "English"),
                    ("es", "Spanish"),
                    ("de", "German"),
                    ("fr", "French"),
                    ("ja", "Japanese"),
                    ("pt", "Portuguese"),
                ],
            )
            .default_value(json!(["en"]))
            .has_many(true),
        )
        .field(
            text("keywords")
                .admin(FieldAdmin::new().description("Keywords for search and discoverability."))
                .has_many(true),
        )
        .into()
}

fn tabs_field() -> Field {
    tabs()
        .tab(overview())
        .tab(
            unnamed_tab("Schedule")
                .description("When and where the talk happens.")
                .field(
                    row()
                        .field(date("startTime").admin(
                            FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" }),
                        ))
                        .field(date("endTime").admin(
                            FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" }),
                        )),
                )
                .field(
                    row()
                        .field(
                            text("room")
                                .admin(FieldAdmin::new().description("Room or stage name.")),
                        )
                        .field(
                            number("capacity")
                                .admin(FieldAdmin::new().description("Maximum seats."))
                                .default_value(100)
                                .min(0),
                        ),
                )
                .field(
                    point("venueLocation").admin(
                        FieldAdmin::new().description("Geographic coordinates of the venue."),
                    ),
                )
                .field(
                    collapsible("Registration")
                        .admin(FieldAdmin::new().init_collapsed(false))
                        .field(date("registrationDeadline").admin(
                            FieldAdmin::new().date(document! { "pickerAppearance": "dayOnly" }),
                        ))
                        .field(text("registrationUrl"))
                        .field(email("contactEmail")),
                ),
        )
        .tab(
            unnamed_tab("Media")
                .description("Hero image, slides, recording, and gallery.")
                .field(upload("heroImage", "uploads").admin(
                    FieldAdmin::new().description("Wide image used on the talk landing page."),
                ))
                .field(
                    row()
                        .field(text("slidesUrl").label("Slides URL"))
                        .field(text("recordingUrl").label("Recording URL")),
                )
                .field(
                    array("gallery")
                        .admin(FieldAdmin::new().description("Photos and graphics for the talk."))
                        .field(upload("image", "uploads").required())
                        .field(text("caption")),
                ),
        )
        .tab(
            unnamed_tab("Content")
                .description("Composable sections shown on the talk page.")
                .field(
                    blocks("sections")
                        .block(talks::hero_block())
                        .block(talks::quote_block())
                        .block(talks::cta_block())
                        .block(talks::image_with_caption_block())
                        .block(talks::qa_block())
                        .labels(Labels::new("Section", "Sections")),
                )
                .field(
                    array("resources")
                        .admin(
                            FieldAdmin::new()
                                .description("Links to slides, recording, docs, code."),
                        )
                        .field(text("label").required())
                        .field(text("url").required())
                        .field(
                            select("type", ["slides", "recording", "docs", "code", "other"])
                                .default_value("docs"),
                        ),
                ),
        )
        .tab(
            unnamed_tab("SEO")
                .description("Search engine and social sharing metadata.")
                .field(
                    collapsible("Meta")
                        .admin(FieldAdmin::new().init_collapsed(false))
                        .field(text("metaTitle"))
                        .field(textarea("metaDescription"))
                        .field(upload("ogImage", "uploads").label("OG Image")),
                ),
        )
        .tab(
            unnamed_tab("Advanced")
                .description("Power-user settings.")
                .field(
                    code("customCss")
                        .admin(FieldAdmin::new().language("css"))
                        .label("Custom CSS"),
                )
                .field(json("customSchema").admin(
                    FieldAdmin::new().description("JSON-LD schema injected into the page head."),
                ))
                .field(
                    group("internalNotes")
                        .admin(FieldAdmin::new().description("Notes visible only to organizers."))
                        .field(textarea("reviewerNotes"))
                        .field(checkbox("flagged").label("Flag for review")),
                ),
        )
        .into()
}

fn talks() -> Collection {
    Collection::new("talks")
        .admin(
            CollectionAdmin::new()
                .default_columns([
                    "title",
                    "track",
                    "startTime",
                    "status",
                    "_status",
                    "updatedAt",
                ])
                .group("Elements")
                .use_as_title("title"),
        )
        .field(tabs_field())
        .field(
            relationship("relatedTalks", "talks")
                .admin(FieldAdmin::new().description("Other talks attendees might enjoy."))
                .has_many(true),
        )
        .field(
            join("referencedBy", "talks", "relatedTalks")
                .admin(FieldAdmin::new().description("Talks that list this one as related.")),
        )
        .field(
            select(
                "status",
                [
                    ("proposed", "Proposed"),
                    ("accepted", "Accepted"),
                    ("confirmed", "Confirmed"),
                    ("cancelled", "Cancelled"),
                ],
            )
            .admin(
                FieldAdmin::new()
                    .description("Workflow status (separate from publish state).")
                    .position(Position::Sidebar),
            )
            .default_value("proposed"),
        )
        .field(
            relationship("organizer", "users").admin(
                FieldAdmin::new()
                    .description("Primary owner of this talk.")
                    .position(Position::Sidebar),
            ),
        )
        .field(
            relationship("coOrganizers", "users")
                .admin(FieldAdmin::new().position(Position::Sidebar))
                .has_many(true),
        )
        .field(
            relationship("_h_tags", "tags")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .description("Hierarchical tags.")
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui/rsc#HierarchyField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .has_many(true)
                .index()
                .label("Tags"),
        )
        .field(
            checkbox("isFeatured")
                .admin(FieldAdmin::new().position(Position::Sidebar))
                .label("Featured"),
        )
        .field(
            checkbox("isVirtual")
                .admin(FieldAdmin::new().position(Position::Sidebar))
                .label("Virtual event"),
        )
        .field(
            number("attendeeCount")
                .admin(
                    FieldAdmin::new()
                        .description("Current registered attendees.")
                        .position(Position::Sidebar),
                )
                .default_value(0),
        )
        .field(
            number("priority")
                .admin(
                    FieldAdmin::new()
                        .description("Sort priority (1–10).")
                        .position(Position::Sidebar),
                )
                .default_value(5)
                .max(10)
                .min(1),
        )
        .versions(
            CollectionVersions::new()
                .drafts(Drafts::new().autosave(Autosave {
                    interval: Some(800),
                    ..Autosave::default()
                }))
                .max_per_doc(25),
        )
}

fn unauthorized_test() -> Collection {
    Collection::new("unauthorized-test")
        .create_access(|_| false)
        .delete_access(|_| false)
        .read_access(|_| true)
        .update_access(|_| false)
        .field(text("title"))
        .versions(false)
        .admin(CollectionAdmin::new().group("Elements"))
}

fn array_fields() -> Collection {
    Collection::new("array-fields")
        .field(
            array("arrayField")
                .field(text("name"))
                .field(text("anotherNestedTextField")),
        )
        .field(array("arrayWithRequiredField").field(text("name").required()))
        .field(
            array("minRows")
                .label("With Min Rows")
                .min_rows(2)
                .field(text("name").label("Name")),
        )
        .field(
            array("nestedArray").label("Nested Array").field(
                array("nestedArrayField")
                    .label("Nested Array Field")
                    .field(text("name").required()),
            ),
        )
        .field(array("arrayWithMaxRows").max_rows(1).field(text("name")))
        .field(
            array("arrayWithDescription")
                .admin(FieldAdmin::new().description("Add items to this array field."))
                .field(text("name")),
        )
        .field(
            array("localizedArray")
                .label("Localized Array (locale fallback)")
                .localized()
                .field(text("name")),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn blocks_fields() -> Collection {
    Collection::new("blocks-fields")
        .field(
            blocks("multipleBlockTypes")
                .label("Multiple Block Types")
                .admin(FieldAdmin::new().description("A block field with multiple block types."))
                .block(collections_blocks::test_block())
                .block(collections_blocks::hero_block())
                .block(collections_blocks::call_to_action_block())
                .block(collections_blocks::image_block())
                .block(collections_blocks::quote_block())
                .block(collections_blocks::content_block())
                .block(collections_blocks::form_block()),
        )
        .field(
            blocks("blocksWithRequiredField")
                .label("Blocks With Required Field")
                .block(collections_blocks::test_block_required()),
        )
        .field(
            blocks("blocksWithMinRows")
                .min_rows(2)
                .block(collections_blocks::test_block()),
        )
        .field(
            blocks("readOnlyBlocks")
                .label("Read Only Blocks")
                .admin(FieldAdmin::new().read_only(true))
                .block(collections_blocks::test_block()),
        )
        .field(
            blocks("nestedBlocksField")
                .label("Nested Blocks")
                .block(collections_blocks::outer_block()),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn checkbox_fields() -> Collection {
    Collection::new("checkbox-fields")
        .field(checkbox("enableFeature").label("Enable Feature"))
        .field(
            checkbox("enableFeatureRequired")
                .label("Enable Feature")
                .required(),
        )
        .field(
            checkbox("enableFeatureDisabled")
                .label("Enable Feature")
                .default_value(true)
                .admin(FieldAdmin::new().read_only(true)),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn code_fields() -> Collection {
    Collection::new("code-fields")
        .field(
            code("javascript").label("JavaScript").required().admin(
                FieldAdmin::new()
                    .language("javascript")
                    .description("Write JavaScript code"),
            ),
        )
        .field(
            code("html").label("HTML").admin(
                FieldAdmin::new()
                    .language("html")
                    .description("Write HTML markup"),
            ),
        )
        .field(
            code("css").label("CSS").admin(
                FieldAdmin::new()
                    .language("css")
                    .description("Write CSS styles"),
            ),
        )
        .field(
            code("typescript").label("TypeScript").admin(
                FieldAdmin::new()
                    .language("typescript")
                    .description("Write TypeScript code"),
            ),
        )
        .field(
            code("readOnly")
                .label("Read Only")
                .admin(
                    FieldAdmin::new()
                        .language("javascript")
                        .description("This field is read only")
                        .read_only(true),
                )
                .default_value("const example = \"read only\";"),
        )
        .field(
            code("disabled")
                .label("Disabled")
                .admin(
                    FieldAdmin::new()
                        .language("javascript")
                        .description("This field is disabled")
                        .disabled(true),
                )
                .default_value("const example = \"disabled\";"),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn collapsible_fields() -> Collection {
    Collection::new("collapsible-fields")
        .field(collapsible("SEO Options").field(text("nestedField").label("Nested Field")))
        .field(
            collapsible("SEO Options")
                .field(text("nestedFieldRequired").label("Nested Field").required()),
        )
        .field(
            collapsible("Nested Collapsible")
                .field(text("outerText").label("Outer Text"))
                .field(
                    collapsible("Inner Collapsible").field(text("innerText").label("Inner Text")),
                ),
        )
        .field(
            collapsible("Collapsed By Default")
                .admin(FieldAdmin::new().init_collapsed(true))
                .field(text("collapsedField").label("Collapsed Field")),
        )
        .field(
            collapsible("Collapsible With Description")
                .admin(FieldAdmin::new().description("This is a collapsible with a description."))
                .field(text("describedField").label("Described Field")),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn date_fields() -> Collection {
    Collection::new("date-fields")
        .field(date("default"))
        .field(
            date("required")
                .required()
                .admin(FieldAdmin::new().description("Select a date from the calendar")),
        )
        .field(
            date("disabled")
                .admin(FieldAdmin::new().disabled(true))
                .default_value("2026-01-15T12:00:00.000Z"),
        )
        .field(
            date("readOnly")
                .admin(FieldAdmin::new().read_only(true))
                .default_value("2026-01-15T12:00:00.000Z"),
        )
        .field(
            date("dayOnly")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayOnly" })),
        )
        .field(
            date("timeOnly")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "timeOnly" })),
        )
        .field(
            date("dayAndTime")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "dayAndTime" })),
        )
        .field(
            date("monthOnly")
                .admin(FieldAdmin::new().date(document! { "pickerAppearance": "monthOnly" })),
        )
        .field(date("withTimezone").timezone(Timezone::Enabled(true)))
        .field(
            date("withTimezoneRequired")
                .timezone(Timezone::Enabled(true))
                .required(),
        )
        .field(
            date("withTimezoneDisabled")
                .timezone(Timezone::Enabled(true))
                .admin(FieldAdmin::new().disabled(true))
                .default_value("2026-01-15T12:00:00.000Z"),
        )
        .field(
            date("withTimezoneReadOnly")
                .timezone(Timezone::Enabled(true))
                .admin(FieldAdmin::new().read_only(true))
                .default_value("2026-01-15T12:00:00.000Z"),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn email_fields() -> Collection {
    Collection::new("email-fields")
        .field(
            email("emailAddress")
                .label("Email Address")
                .admin(FieldAdmin::new().description("The primary contact email for this account")),
        )
        .field(
            email("emailAddressRequired")
                .label("Email Address")
                .required()
                .admin(FieldAdmin::new().description("The primary contact email for this account")),
        )
        .field(
            email("emailAddressDisabled").label("Email Address").admin(
                FieldAdmin::new()
                    .read_only(true)
                    .description("The primary contact email for this account"),
            ),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn group_fields() -> Collection {
    Collection::new("group-fields")
        .field(
            group("shippingInfo")
                .label("Shipping Info")
                .admin(FieldAdmin::new().description("Enter the shipping address details"))
                .field(text("name").label("Name"))
                .field(text("address").label("Address")),
        )
        .field(
            group("contactInfo").label("Contact Info").field(
                email("emailAddress").label("Email Address").admin(
                    FieldAdmin::new().description("The primary contact email for this account"),
                ),
            ),
        )
        .field(
            group("requiredInfo")
                .label("Required Info")
                .admin(
                    FieldAdmin::new()
                        .description("This group has required fields to test error state"),
                )
                .field(text("requiredField").label("Required Field").required())
                .field(text("anotherRequired").label("Another Required").required()),
        )
        .field(
            group("unnamedGroup").label("").field(
                text("unnamedGroupField")
                    .label("Field in Unnamed Group")
                    .required(),
            ),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn join_fields() -> Collection {
    Collection::new("join-fields")
        .admin(CollectionAdmin::new().use_as_title("name").group("Fields"))
        .field(text("name").required())
        .field(
            join("relatedPosts", "join-posts", "category")
                .label("Related Posts")
                .admin(FieldAdmin::new().description(
                    "This is a join field description. It’s pretty long so I can see \
        how the spacing looks when the text reaches all the way across \
        and is below the other controls.",
                )),
        )
        .field(
            join("postsWithColumns", "join-posts", "category")
                .label("Posts (Custom Columns)")
                .admin(
                    FieldAdmin::new()
                        .default_columns(["title", "_status", "createdAt"])
                        .description("Join field with custom default columns"),
                ),
        )
        .field(
            join("postsLimited", "join-posts", "category")
                .label("Posts (Limited)")
                .default_limit(3)
                .admin(FieldAdmin::new().description("Join field with default limit of 3")),
        )
        .field(
            join("postsSorted", "join-posts", "category")
                .label("Posts (Sorted)")
                .default_sort("-title")
                .admin(FieldAdmin::new().description("Join field sorted by title descending")),
        )
        .field(
            join("postsNoRowTypes", "join-posts", "category")
                .label("Posts (No Row Types)")
                .admin(
                    FieldAdmin::new()
                        .disable_row_types(true)
                        .description("Join field with row types disabled"),
                ),
        )
        .field(
            group("group").label("Grouped Join Field").field(
                join("groupedPosts", "join-posts", "category")
                    .label("Grouped Posts")
                    .admin(FieldAdmin::new().description("Join field inside a group")),
            ),
        )
        .versions(false)
}

fn join_posts() -> Collection {
    Collection::new("join-posts")
        .admin(CollectionAdmin::new().use_as_title("title").group("Fields"))
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").required())
        .field(
            relationship("category", "join-fields")
                .admin(FieldAdmin::new().description("The parent category (used by join fields)")),
        )
}

fn json_fields() -> Collection {
    Collection::new("json-fields")
        .field(
            json("json")
                .label("JSON Data")
                .admin(FieldAdmin::new().description("Enter valid JSON data")),
        )
        .field(
            json("jsonRequired")
                .label("JSON Required")
                .required()
                .admin(FieldAdmin::new().description("This field is required")),
        )
        .field(
            json("jsonReadOnly")
                .label("JSON Read Only")
                .admin(
                    FieldAdmin::new()
                        .description("This field is read only")
                        .read_only(true),
                )
                .default_value(json!({ "example": "read only" })),
        )
        .field(
            json("jsonDisabled")
                .label("JSON Disabled")
                .admin(
                    FieldAdmin::new()
                        .description("This field is disabled")
                        .disabled(true),
                )
                .default_value(json!({ "example": "disabled" })),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn number_fields() -> Collection {
    Collection::new("number-fields")
        .field(
            number("price")
                .label("Price")
                .admin(FieldAdmin::new().description("Listed price in USD, excluding tax")),
        )
        .field(
            number("priceRequired")
                .label("Price (Required)")
                .required()
                .admin(FieldAdmin::new().description("Listed price in USD, excluding tax")),
        )
        .field(
            number("priceDisabled")
                .label("Price (Disabled)")
                .default_value(99.99)
                .admin(
                    FieldAdmin::new()
                        .disabled(true)
                        .description("Listed price in USD, excluding tax"),
                ),
        )
        .field(
            number("priceReadOnly")
                .label("Price (Read Only)")
                .default_value(149.99)
                .admin(
                    FieldAdmin::new()
                        .read_only(true)
                        .description("Listed price in USD, excluding tax"),
                ),
        )
        .field(
            number("prices")
                .has_many(true)
                .label("Prices")
                .default_value(json!([123, 456, 789]))
                .admin(FieldAdmin::new().description("Listed prices in USD, excluding tax")),
        )
        .field(
            number("pricesReadOnly")
                .has_many(true)
                .label("Prices (Read Only)")
                .default_value(json!([123, 456, 789]))
                .admin(
                    FieldAdmin::new()
                        .read_only(true)
                        .description("Listed prices in USD, excluding tax"),
                ),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn password_fields() -> Collection {
    Collection::new("password-fields")
        .field(
            text("password").label("Password").admin(
                FieldAdmin::new()
                    .description("Must be at least 8 characters")
                    .components(FieldComponents {
                        field: Some("/collections/Password/Field#CustomPasswordField".into()),
                        ..FieldComponents::default()
                    }),
            ),
        )
        .field(
            text("passwordRequired")
                .label("Password (Required)")
                .required()
                .admin(
                    FieldAdmin::new()
                        .description("Must be at least 8 characters")
                        .components(FieldComponents {
                            field: Some("/collections/Password/Field#CustomPasswordField".into()),
                            ..FieldComponents::default()
                        }),
                ),
        )
        .field(
            text("passwordDisabled").label("Password (Disabled)").admin(
                FieldAdmin::new()
                    .read_only(true)
                    .description("Must be at least 8 characters")
                    .components(FieldComponents {
                        field: Some(
                            "/collections/Password/Field#CustomPasswordFieldReadOnly".into(),
                        ),
                        ..FieldComponents::default()
                    }),
            ),
        )
        .field(
            text("passwordWithDefault")
                .label("Password (With Default)")
                .default_value("test")
                .admin(
                    FieldAdmin::new()
                        .description("Has a default value")
                        .components(FieldComponents {
                            field: Some("/collections/Password/Field#CustomPasswordField".into()),
                            ..FieldComponents::default()
                        }),
                ),
        )
        .field(
            text("confirmPassword")
                .label("Confirm Password")
                .default_value("test")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some("/collections/Password/Field#CustomConfirmPasswordField".into()),
                    ..FieldComponents::default()
                })),
        )
        .field(
            text("confirmPasswordDisabled")
                .label("Confirm Password (Disabled)")
                .admin(
                    FieldAdmin::new()
                        .read_only(true)
                        .components(FieldComponents {
                            field: Some(
                                "/collections/Password/Field#CustomConfirmPasswordFieldDisabled"
                                    .into(),
                            ),
                            ..FieldComponents::default()
                        }),
                ),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn point_fields() -> Collection {
    Collection::new("point-fields")
        .field(point("location").label("Location"))
        .field(
            point("locationRequired")
                .label("Location")
                .required()
                .admin(FieldAdmin::new().description(
                    "This is an example of a required point field. Try to submit the \
        form without filling out this field to see the validation error.",
                )),
        )
        .field(
            point("locationDisabled")
                .label("Location")
                .admin(
                    FieldAdmin::new()
                        .description(
                            "This field is disabled because it is readOnly in the admin config.",
                        )
                        .read_only(true),
                )
                .default_value(json!([0, 0])),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn radio_fields() -> Collection {
    Collection::new("radio-fields")
        .field(
            radio(
                "contentType",
                [
                    ("article", "Article"),
                    ("video", "Video"),
                    ("podcast", "Podcast"),
                ],
            )
            .label("Content Type")
            .admin(
                FieldAdmin::new().description("Choose the type of content this entry represents."),
            ),
        )
        .field(
            radio(
                "contentTypeRequired",
                [
                    ("article", "Article"),
                    ("video", "Video"),
                    ("podcast", "Podcast"),
                ],
            )
            .label("Content Type (Required)")
            .required()
            .admin(
                FieldAdmin::new()
                    .description("Choose the type of content this required field represents."),
            ),
        )
        .field(
            radio(
                "contentTypeDisabled",
                [
                    ("article", "Article"),
                    ("video", "Video"),
                    ("podcast", "Podcast"),
                ],
            )
            .label("Content Type (Disabled)")
            .default_value("video")
            .admin(
                FieldAdmin::new()
                    .disabled(true)
                    .description("This disabled radio field still renders its description text."),
            ),
        )
        .field(
            radio(
                "contentTypeReadOnly",
                [
                    ("article", "Article"),
                    ("video", "Video"),
                    ("podcast", "Podcast"),
                ],
            )
            .label("Content Type (Read Only)")
            .default_value("podcast")
            .admin(FieldAdmin::new().read_only(true).description(
                "This read-only radio field should keep consistent description spacing.",
            )),
        )
        .field(
            radio(
                "contentTypeVertical",
                [
                    ("article", "Article"),
                    ("video", "Video"),
                    ("podcast", "Podcast"),
                ],
            )
            .label("Content Type (Vertical)")
            .admin(
                FieldAdmin::new()
                    .layout("vertical")
                    .description("Vertical radio options should match field description spacing."),
            ),
        )
        .field(
            radio(
                "contentTypeVerticalRequired",
                [
                    ("article", "Article"),
                    ("video", "Video"),
                    ("podcast", "Podcast"),
                ],
            )
            .label("Content Type (Vertical, Required)")
            .required()
            .admin(
                FieldAdmin::new()
                    .layout("vertical")
                    .description("Required vertical radio field with description text."),
            ),
        )
        .field(
            radio(
                "contentTypeVerticalDisabled",
                [
                    ("article", "Article"),
                    ("video", "Video"),
                    ("podcast", "Podcast"),
                ],
            )
            .label("Content Type (Vertical, Disabled)")
            .default_value("article")
            .admin(
                FieldAdmin::new()
                    .layout("vertical")
                    .disabled(true)
                    .description("Disabled vertical radio field with description text."),
            ),
        )
        .field(
            radio(
                "contentTypeVerticalReadOnly",
                [
                    ("article", "Article"),
                    ("video", "Video"),
                    ("podcast", "Podcast"),
                ],
            )
            .label("Content Type (Vertical, Read Only)")
            .default_value("video")
            .admin(
                FieldAdmin::new()
                    .layout("vertical")
                    .read_only(true)
                    .description("Read-only vertical radio field with description text."),
            ),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn relationship_fields() -> Collection {
    Collection::new("relationship-fields")
        .field(
            relationship("author", "users")
                .label("Author")
                .admin(FieldAdmin::new().description("The author of this post")),
        )
        .field(
            relationship("authorWithDrawer", "users")
                .label("Author (Drawer)")
                .admin(
                    FieldAdmin::new()
                        .appearance("drawer")
                        .description("Relationship with drawer appearance"),
                ),
        )
        .field(
            relationship("authorRequired", "users")
                .label("Author")
                .required()
                .admin(FieldAdmin::new().description("The author of this post")),
        )
        .field(
            relationship("relatedPosts", "text-fields")
                .has_many(true)
                .label("Related Posts")
                .admin(FieldAdmin::new().description("Select related posts")),
        )
        .field(
            relationship("authorDisabled", "users")
                .label("Author (Disabled)")
                .admin(
                    FieldAdmin::new()
                        .disabled(true)
                        .description("This field is disabled"),
                ),
        )
        .field(
            relationship("authorReadOnly", "users")
                .label("Author (Read Only)")
                .admin(
                    FieldAdmin::new()
                        .read_only(true)
                        .description("This field is read-only"),
                ),
        )
        .field(
            relationship("polymorphic", ["users", "text-fields"])
                .label("Polymorphic")
                .admin(FieldAdmin::new().description("Can relate to users or text fields")),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn rich_text_fields_fields() -> Vec<Field> {
    vec![rich_text("caption").into(), text("altText").into()]
}

fn banner() -> Block {
    Block::new("banner")
        .field(select("style", ["info", "warning", "error", "success"]))
        .field(rich_text("content"))
}

fn highlight() -> Block {
    Block::new("highlight")
        .field(text("text"))
        .field(select("color", ["yellow", "green", "blue", "pink"]))
}

// Not ported yet: jsx, v4/collections/RichText/index.ts:108
fn code_block() -> Block {
    Block::new("Code")
        .admin(
            BlockAdmin::new()
                .components([(
                    "Block".to_string(),
                    Component::with_props(
                        "@payloadcms/richtext-lexical/client#CodeBlockBlockComponent",
                        document! {},
                    ),
                )])
                .jsx("@payloadcms/richtext-lexical/client#codeConverterClient"),
        )
        .field(
            select(
                "language",
                [
                    ("abap", "ABAP"),
                    ("apex", "Apex"),
                    ("azcli", "Azure CLI"),
                    ("bat", "Batch"),
                    ("bicep", "Bicep"),
                    ("cameligo", "CameLIGO"),
                    ("clojure", "Clojure"),
                    ("coffee", "CoffeeScript"),
                    ("cpp", "C++"),
                    ("csharp", "C#"),
                    ("csp", "CSP"),
                    ("css", "CSS"),
                    ("cypher", "Cypher"),
                    ("dart", "Dart"),
                    ("dockerfile", "Dockerfile"),
                    ("ecl", "ECL"),
                    ("elixir", "Elixir"),
                    ("flow9", "Flow9"),
                    ("freemarker2", "FreeMarker 2"),
                    ("fsharp", "F#"),
                    ("go", "Go"),
                    ("graphql", "GraphQL"),
                    ("handlebars", "Handlebars"),
                    ("hcl", "HCL"),
                    ("html", "HTML"),
                    ("ini", "INI"),
                    ("java", "Java"),
                    ("javascript", "JavaScript"),
                    ("julia", "Julia"),
                    ("kotlin", "Kotlin"),
                    ("less", "Less"),
                    ("lexon", "Lexon"),
                    ("liquid", "Liquid"),
                    ("lua", "Lua"),
                    ("m3", "M3"),
                    ("markdown", "Markdown"),
                    ("mdx", "MDX"),
                    ("mips", "MIPS"),
                    ("msdax", "DAX"),
                    ("mysql", "MySQL"),
                    ("objective-c", "Objective-C"),
                    ("pascal", "Pascal"),
                    ("pascaligo", "PascaLIGO"),
                    ("perl", "Perl"),
                    ("pgsql", "PostgreSQL"),
                    ("php", "PHP"),
                    ("pla", "PLA"),
                    ("plaintext", "Plain Text"),
                    ("postiats", "Postiats"),
                    ("powerquery", "Power Query"),
                    ("powershell", "PowerShell"),
                    ("protobuf", "Protobuf"),
                    ("pug", "Pug"),
                    ("python", "Python"),
                    ("qsharp", "Q#"),
                    ("r", "R"),
                    ("razor", "Razor"),
                    ("redis", "Redis"),
                    ("redshift", "Amazon Redshift"),
                    ("restructuredtext", "reStructuredText"),
                    ("ruby", "Ruby"),
                    ("rust", "Rust"),
                    ("sb", "Small Basic"),
                    ("scala", "Scala"),
                    ("scheme", "Scheme"),
                    ("scss", "SCSS"),
                    ("shell", "Shell"),
                    ("solidity", "Solidity"),
                    ("sophia", "Sophia"),
                    ("sparql", "SPARQL"),
                    ("sql", "SQL"),
                    ("st", "Structured Text"),
                    ("swift", "Swift"),
                    ("systemverilog", "SystemVerilog"),
                    ("tcl", "Tcl"),
                    ("twig", "Twig"),
                    ("typescript", "TypeScript"),
                    ("typespec", "TypeSpec"),
                    ("vb", "Visual Basic"),
                    ("wgsl", "WGSL"),
                    ("xml", "XML"),
                    ("yaml", "YAML"),
                ],
            )
            .admin(FieldAdmin::new().hidden(true))
            .default_value("abap"),
        )
        .field(
            code("code")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some(Component::with_props(
                        "@payloadcms/richtext-lexical/client#CodeComponent",
                        document! {},
                    )),
                    ..FieldComponents::default()
                }))
                .label(""),
        )
}

fn rich_text_fields() -> Collection {
    Collection::new("rich-text-fields")
        .versions(CollectionVersions::new().drafts(true))
        .field(
            rich_text("content")
                .admin(FieldAdmin::new().description("The main content of the document."))
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.extend([
                        fixed_toolbar_feature().into(),
                        upload_feature()
                            .collection("uploads", rich_text_fields_fields())
                            .into(),
                        blocks_feature()
                            .block(banner())
                            .inline_block(highlight())
                            .into(),
                    ]);
                    features
                })),
        )
        .field(
            rich_text("table")
                .admin(
                    FieldAdmin::new()
                        .description("Rich text table field used to validate description spacing."),
                )
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.extend([fixed_toolbar_feature().into(), table_feature()]);
                    features
                })),
        )
        .field(
            rich_text("code")
                .admin(FieldAdmin::new().description(
                    "Rich text code block field used to validate description spacing.",
                ))
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.extend([
                        fixed_toolbar_feature().into(),
                        blocks_feature().block(code_block()).into(),
                    ]);
                    features
                })),
        )
        .field(
            rich_text("typography")
                .admin(FieldAdmin::new().description(
                    "Rich text typography field used to validate description spacing.",
                ))
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.push(fixed_toolbar_feature().into());
                    features
                })),
        )
        .field(
            rich_text("lists")
                .admin(
                    FieldAdmin::new()
                        .description("Rich text list field used to validate description spacing."),
                )
                .editor(lexical().features_with(|args| {
                    let mut features = args.default_features;
                    features.push(fixed_toolbar_feature().into());
                    features
                })),
        )
        .admin(CollectionAdmin::new().group("Fields"))
}

fn row_fields() -> Collection {
    Collection::new("row-fields")
        .field(
            row()
                .field(
                    text("firstName")
                        .label("First Name")
                        .admin(FieldAdmin::new().width("50%")),
                )
                .field(
                    text("lastName")
                        .label("Last Name")
                        .admin(FieldAdmin::new().width("50%")),
                ),
        )
        .field(
            row()
                .field(
                    text("city")
                        .label("City")
                        .admin(FieldAdmin::new().width("50%")),
                )
                .field(
                    text("state")
                        .label("State")
                        .admin(FieldAdmin::new().width("25%")),
                )
                .field(
                    text("zip")
                        .label("Zip")
                        .admin(FieldAdmin::new().width("25%")),
                ),
        )
        .field(
            row()
                .field(
                    email("email")
                        .label("Email")
                        .admin(FieldAdmin::new().width("50%")),
                )
                .field(
                    text("phone")
                        .label("Phone")
                        .admin(FieldAdmin::new().width("25%")),
                )
                .field(
                    checkbox("newsletter")
                        .label("Subscribe to newsletter")
                        .admin(FieldAdmin::new().width("25%")),
                ),
        )
        .field(
            row()
                .field(
                    select(
                        "category",
                        [("a", "Option A"), ("b", "Option B"), ("c", "Option C")],
                    )
                    .label("Category")
                    .admin(FieldAdmin::new().width("50%")),
                )
                .field(
                    number("quantity")
                        .label("Quantity")
                        .admin(FieldAdmin::new().width("50%")),
                ),
        )
        .field(
            row()
                .field(text("autoWidthA").label("Auto Width A"))
                .field(text("autoWidthB").label("Auto Width B")),
        )
        .field(
            row()
                .field(
                    text("explicit30")
                        .label("30% Width")
                        .admin(FieldAdmin::new().width("30%")),
                )
                .field(text("autoFill").label("Auto Fill Remaining")),
        )
        .field(
            row()
                .field(text("q1").label("Q1").admin(FieldAdmin::new().width("25%")))
                .field(text("q2").label("Q2").admin(FieldAdmin::new().width("25%")))
                .field(text("q3").label("Q3").admin(FieldAdmin::new().width("25%")))
                .field(text("q4").label("Q4").admin(FieldAdmin::new().width("25%"))),
        )
        .field(
            row()
                .field(
                    collapsible("Billing Address")
                        .admin(FieldAdmin::new().width("50%"))
                        .field(text("billingStreet").label("Street"))
                        .field(text("billingCity").label("City")),
                )
                .field(
                    collapsible("Shipping Address")
                        .admin(FieldAdmin::new().width("50%"))
                        .field(text("shippingStreet").label("Street"))
                        .field(text("shippingCity").label("City")),
                ),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn select_fields() -> Collection {
    Collection::new("select-fields")
        .admin(CollectionAdmin::new().group_by(true).group("Fields"))
        .enable_query_presets(true)
        .field(
            select(
                "status",
                [
                    ("draft", "Draft"),
                    ("published", "Published"),
                    ("archived", "Archived"),
                ],
            )
            .label("Status")
            .admin(FieldAdmin::new().description("The current publication status of this post")),
        )
        .field(
            select(
                "statusRequired",
                [
                    ("draft", "Draft"),
                    ("published", "Published"),
                    ("archived", "Archived"),
                ],
            )
            .label("Status")
            .required()
            .admin(FieldAdmin::new().description("The current publication status of this post")),
        )
        .field(
            select(
                "statusDisabled",
                [
                    ("draft", "Draft"),
                    ("published", "Published"),
                    ("archived", "Archived"),
                ],
            )
            .label("Status (Disabled)")
            .default_value("draft")
            .admin(
                FieldAdmin::new()
                    .disabled(true)
                    .description("This field is disabled"),
            ),
        )
        .field(
            select(
                "statusReadOnly",
                [
                    ("draft", "Draft"),
                    ("published", "Published"),
                    ("archived", "Archived"),
                ],
            )
            .label("Status (Read Only)")
            .default_value("published")
            .admin(
                FieldAdmin::new()
                    .read_only(true)
                    .description("This field is read-only"),
            ),
        )
        .field(
            select(
                "tags",
                [
                    ("technology", "Technology"),
                    ("design", "Design"),
                    ("marketing", "Marketing"),
                    ("engineering", "Engineering"),
                    ("product", "Product"),
                ],
            )
            .label("Tags")
            .has_many(true)
            .admin(FieldAdmin::new().description("Select multiple tags")),
        )
        .field(
            select(
                "tagsRequired",
                [
                    ("technology", "Technology"),
                    ("design", "Design"),
                    ("marketing", "Marketing"),
                    ("engineering", "Engineering"),
                    ("product", "Product"),
                ],
            )
            .label("Tags (Required)")
            .has_many(true)
            .required()
            .admin(FieldAdmin::new().description("At least one tag is required")),
        )
        .field(
            select(
                "tagsReadOnly",
                [
                    ("technology", "Technology"),
                    ("design", "Design"),
                    ("marketing", "Marketing"),
                    ("engineering", "Engineering"),
                    ("product", "Product"),
                ],
            )
            .label("Tags (Read Only)")
            .has_many(true)
            .default_value(json!(["technology", "design"]))
            .admin(
                FieldAdmin::new()
                    .read_only(true)
                    .description("These tags cannot be changed"),
            ),
        )
        .field(
            select(
                "tagsWithManyValues",
                [
                    ("technology", "Technology"),
                    ("design", "Design"),
                    ("marketing", "Marketing"),
                    ("engineering", "Engineering"),
                    ("product", "Product"),
                ],
            )
            .label("Tags (Many Values)")
            .has_many(true)
            .default_value(json!([
                "technology",
                "design",
                "marketing",
                "engineering",
                "product"
            ]))
            .admin(FieldAdmin::new().description("Has many values to test wrapping")),
        )
        .versions(false)
}

fn slug_fields() -> Collection {
    Collection::new("slug-fields")
        .field(text("title").label("Title").default_value("Example Title"))
        .field(
            slug("slug")
                .label("Default Slug")
                .use_as_slug("title")
                .admin(FieldAdmin::new().description("This is the default slug field")),
        )
        .field(
            text("requiredTitle")
                .label("Required Title")
                .required()
                .default_value("Required Example Title"),
        )
        .field(
            slug("requiredSlug")
                .label("Required Slug")
                .use_as_slug("requiredTitle"),
        )
        .field(
            text("readOnlyTitle")
                .label("Read Only Title")
                .default_value("Read Only Title Value")
                .admin(FieldAdmin::new().read_only(true)),
        )
        .field(
            slug("readOnlySlug")
                .label("Read Only Slug")
                .default_value("read-only-slug-value")
                .use_as_slug("readOnlyTitle")
                .admin(FieldAdmin::new().read_only(true)),
        )
        .field(
            collapsible("More Slug Examples")
                .admin(FieldAdmin::new().init_collapsed(false))
                .field(text("longTitle").label("Long Title").default_value(
                    "This is a very long title that should generate a very long slug value",
                ))
                .field(
                    slug("longSlug")
                        .label("Long Slug (tests text overflow)")
                        .use_as_slug("longTitle")
                        .admin(FieldAdmin::new().description(
                            "This slug has a long value to test text-overflow behavior",
                        )),
                )
                .field(
                    text("placeholderTitle")
                        .label("Placeholder Title")
                        .default_value("Placeholder Example Title"),
                )
                .field(
                    slug("placeholderSlug")
                        .label("Slug with Placeholder")
                        .use_as_slug("placeholderTitle")
                        .admin(FieldAdmin::new().placeholder("enter-a-slug-here")),
                )
                .field(
                    text("lockedTitle")
                        .label("Locked Title")
                        .default_value("Locked Example"),
                )
                .field(
                    slug("lockedSlug")
                        .label("Locked Slug (default state)")
                        .default_value("locked-example")
                        .use_as_slug("lockedTitle")
                        .admin(
                            FieldAdmin::new().description(
                                "This slug starts with a value to show the locked state",
                            ),
                        ),
                ),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn tabs_fields_tabs() -> Field {
    tabs()
        .tab(
            unnamed_tab("Content")
                .description("Main content fields for the post")
                .field(text("title").label("Title"))
                .field(
                    rich_text("postContent")
                        .label("Post Content")
                        .editor(lexical()),
                ),
        )
        .tab(
            unnamed_tab("Media")
                .description("Media and images for the post")
                .field(text("featuredImage").label("Featured Image").required()),
        )
        .tab(
            unnamed_tab("SEO")
                .description("Search engine optimization settings")
                .field(text("metaTitle").label("Meta Title"))
                .field(textarea("metaDescription").label("Meta Description")),
        )
        .tab(
            unnamed_tab("Settings")
                .description("Publication and scheduling settings")
                .field(date("publishedAt").label("Published At")),
        )
        .tab(
            unnamed_tab("Analytics")
                .description("View statistics and engagement metrics")
                .field(number("viewCount").label("View Count")),
        )
        .tab(
            unnamed_tab("Categories")
                .description("Categorization and tagging")
                .field(text("category").label("Category")),
        )
        .tab(
            unnamed_tab("Author Info")
                .description("Author details and attribution")
                .field(text("authorName").label("Author Name")),
        )
        .tab(
            unnamed_tab("Related Posts")
                .description("Links to related content")
                .field(text("relatedPosts").label("Related Posts")),
        )
        .tab(
            unnamed_tab("Comments")
                .description("Comment moderation settings")
                .field(checkbox("commentsEnabled").label("Comments Enabled")),
        )
        .tab(
            unnamed_tab("Social Sharing")
                .description("Social media sharing configuration")
                .field(text("socialImage").label("Social Image")),
        )
        .tab(
            unnamed_tab("Advanced Options")
                .description("Advanced customization options")
                .field(textarea("customCSS").label("Custom CSS")),
        )
        .tab(
            unnamed_tab("Permissions")
                .description("Access control and visibility settings")
                .field(select("visibility", ["public", "private", "draft"]).label("Visibility")),
        )
        .into()
}

fn tabs_fields() -> Collection {
    Collection::new("tabs-fields")
        .field(tabs_fields_tabs())
        .field(
            group("sidebarGroup").label("Sidebar Settings").field(
                tabs()
                    .tab(
                        unnamed_tab("Widgets")
                            .description("Widget configuration for the sidebar")
                            .field(checkbox("showRecentPosts").label("Show Recent Posts"))
                            .field(checkbox("showCategories").label("Show Categories")),
                    )
                    .tab(
                        unnamed_tab("Ads")
                            .description("Advertisement placement settings")
                            .field(textarea("adCode").label("Ad Code")),
                    )
                    .tab(
                        unnamed_tab("Custom HTML")
                            .description("Custom sidebar HTML content")
                            .field(textarea("customHTML").label("Custom HTML")),
                    ),
            ),
        )
        .field(
            collapsible("Advanced Tabs Settings").field(
                tabs()
                    .tab(
                        unnamed_tab("Integrations")
                            .description("Integration settings for third-party services")
                            .field(text("apiKey").label("API Key"))
                            .field(text("webhookUrl").label("Webhook URL")),
                    )
                    .tab(
                        unnamed_tab("Notifications")
                            .description("Notification preferences and settings")
                            .field(checkbox("emailNotifications").label("Email Notifications"))
                            .field(checkbox("pushNotifications").label("Push Notifications")),
                    )
                    .tab(
                        unnamed_tab("Backup")
                            .description("Backup and restore options")
                            .field(checkbox("autoBackup").label("Auto Backup"))
                            .field(
                                select("backupFrequency", ["daily", "weekly", "monthly"])
                                    .label("Backup Frequency"),
                            ),
                    ),
            ),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn text_fields() -> Collection {
    Collection::new("text-fields")
        .admin(CollectionAdmin::new().use_as_title("title").group("Fields"))
        .field(
            text("title")
                .required()
                .default_value("slug-value")
                .admin(FieldAdmin::new().description("The public-facing title of this post")),
        )
        .field(
            text("favoriteFruit")
                .has_many(true)
                .label("Favorite Fruit")
                .default_value(json!([
                    "Apples",
                    "Oranges",
                    "Strawberries",
                    "Grapes",
                    "Pineapples",
                    "Bananas",
                    "Raspberries",
                    "Blueberries",
                ]))
                .admin(FieldAdmin::new().description("List your favorite fruits")),
        )
        .field(
            text("textDisabled")
                .label("Disabled Text")
                .default_value("slug-value")
                .admin(
                    FieldAdmin::new()
                        .disabled(true)
                        .description("This field is disabled"),
                ),
        )
        .field(
            text("textReadOnly")
                .label("Read Only Text")
                .default_value("slug-value")
                .admin(
                    FieldAdmin::new()
                        .read_only(true)
                        .description("This field is read-only"),
                ),
        )
        .field(
            relationship("_h_tags", "tags")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .description("Tags for this post (hierarchy field)")
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui/rsc#HierarchyField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .has_many(true)
                .index()
                .label("Tags"),
        )
        .field(
            unnamed_group()
                .label("Relationship/Tags Group")
                .admin(FieldAdmin::new().description(
                    "Helper fields for testing relationship-type field visuals (join, \
        hierarchy/tags)",
                ))
                .field(
                    join("relatedFrom", "relationship-fields", "relatedPosts")
                        .admin(FieldAdmin::new().description("Documents that reference this post")),
                ),
        )
        .versions(false)
}

fn textarea_fields() -> Collection {
    Collection::new("textarea-fields")
        .field(
            textarea("content")
                .label("Content")
                .admin(FieldAdmin::new().description("The main body content for this entry")),
        )
        .field(
            textarea("contentRequired")
                .label("Content Required")
                .required()
                .admin(FieldAdmin::new().description("This field is required")),
        )
        .field(
            textarea("contentReadOnly")
                .label("Content Read Only")
                .default_value(
                    "Payload is the open-source, fullstack Next.js framework, giving \
        you instant backend superpowers.",
                )
                .admin(
                    FieldAdmin::new()
                        .read_only(true)
                        .description("This field is read-only"),
                ),
        )
        .field(
            textarea("contentDisabled")
                .label("Content Disabled")
                .default_value(
                    "Payload is the open-source, fullstack Next.js framework, giving \
        you instant backend superpowers.",
                )
                .admin(
                    FieldAdmin::new()
                        .disabled(true)
                        .description("This field is disabled"),
                ),
        )
        .versions(false)
        .admin(CollectionAdmin::new().group("Fields"))
}

fn folders() -> Collection {
    Collection::new("folders")
        .admin(
            CollectionAdmin::new()
                .use_as_title("name")
                .group("Hierarchy"),
        )
        .field(text("name").required())
        .folders(
            Hierarchy::new()
                .admin(HierarchyAdmin {
                    tree_limit: Some(4),
                    ..HierarchyAdmin::default()
                })
                .parent_field_name("parent"),
        )
        .versions(false)
}

fn folder_items() -> Collection {
    Collection::new("folder-items")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group("Hierarchy"),
        )
        .field(text("title").required())
        .field(
            relationship("_h_folders", "folders")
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
        .versions(false)
}

fn tags() -> Collection {
    Collection::new("tags")
        .admin(
            CollectionAdmin::new()
                .use_as_title("name")
                .group("Hierarchy"),
        )
        .labels(Labels::new("Tag", "Tags"))
        .field(text("name").required())
        .field(textarea("description"))
        .tags(
            Hierarchy::new()
                .admin(HierarchyAdmin {
                    tree_limit: Some(4),
                    ..HierarchyAdmin::default()
                })
                .collection_specific(CollectionSpecific {
                    field_name: Some("allowedCollections".into()),
                }),
        )
        .versions(false)
}

fn tag_items() -> Collection {
    Collection::new("tag-items")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group("Hierarchy"),
        )
        .labels(Labels::new("Tag Item", "Tag Items"))
        .field(text("title").required())
        .field(textarea("description"))
        .field(
            relationship("_h_tags", "tags")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui/rsc#HierarchyField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .has_many(true)
                .index()
                .label("Tags"),
        )
        .versions(false)
}

fn rubbish() -> Collection {
    Collection::new("rubbish")
        .labels(Labels::new("Rubbish", "Rubbish"))
        .admin(CollectionAdmin::new().use_as_title("title").group("Trash"))
        .trash(true)
        .field(text("title").required())
        .versions(false)
}

fn rubbish_with_drafts() -> Collection {
    Collection::new("rubbish-with-drafts")
        .labels(Labels::new("Rubbish With Drafts", "Rubbish With Drafts"))
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group("Trash With Drafts"),
        )
        .trash(true)
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").required())
}

fn uploads() -> Collection {
    Collection::new("uploads")
        .admin(CollectionAdmin::new().group("Uploads"))
        .upload(true)
        .field(text("alt").label("Alt Text"))
        .versions(false)
}

fn upload_fields() -> Collection {
    Collection::new("upload-fields")
        .admin(CollectionAdmin::new().group("Uploads"))
        .field(upload("heroImage", "uploads").label("Hero Image"))
        .field(upload("heroImageRequired", "uploads").required())
        .field(upload("heroImageReadOnly", "uploads").admin(FieldAdmin::new().read_only(true)))
        .field(upload("heroImageHasMany", "uploads").has_many(true))
        .field(
            upload("heroImageHasManyReadOnly", "uploads")
                .has_many(true)
                .label("Hero Images (Has Many, Read Only)")
                .admin(FieldAdmin::new().read_only(true)),
        )
        .versions(false)
}

fn autosave() -> Collection {
    Collection::new("autosave")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group("Versions"),
        )
        .versions(CollectionVersions::new().drafts(Drafts::new().autosave(true)))
        .field(text("title").required())
}

fn text_block() -> Block {
    Block::new("textBlock").field(text("blockText"))
}

fn number_block() -> Block {
    Block::new("numberBlock").field(number("blockNumber"))
}

fn versions_diff() -> Collection {
    Collection::new("versions-diff")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group("Versions"),
        )
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").localized().required())
        .field(
            array("array")
                .field(text("arrayText"))
                .field(array("nestedArray").field(text("nestedText"))),
        )
        .field(blocks("blocks").block(text_block()).block(number_block()))
        .field(checkbox("checkbox"))
        .field(code("code"))
        .field(date("date"))
        .field(textarea("description"))
        .field(email("email"))
        .field(
            group("group")
                .field(text("nestedText"))
                .field(number("nestedNumber")),
        )
        .field(json("json"))
        .field(number("number"))
        .field(number("numberMany").has_many(true))
        .field(point("point"))
        .field(radio(
            "radio",
            [("small", "Small"), ("medium", "Medium"), ("large", "Large")],
        ))
        .field(relationship("relationship", "tags"))
        .field(relationship("relationshipMany", "tags").has_many(true))
        .field(select(
            "select",
            [
                ("option-1", "Option 1"),
                ("option-2", "Option 2"),
                ("option-3", "Option 3"),
            ],
        ))
        .field(
            select(
                "selectMany",
                [
                    ("option-1", "Option 1"),
                    ("option-2", "Option 2"),
                    ("option-3", "Option 3"),
                ],
            )
            .has_many(true),
        )
        .field(
            tabs()
                .tab(unnamed_tab("Tab One").field(text("tabText")))
                .tab(unnamed_tab("Tab Two").field(number("tabNumber"))),
        )
        .field(upload("upload", "uploads"))
        .field(upload("uploadMany", "uploads").has_many(true))
}

fn draft_versions() -> Collection {
    Collection::new("draft-versions")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns(["title", "status", "createdAt"])
                .group("Versions"),
        )
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").required())
        .field(textarea("content"))
        .field(relationship("author", "users"))
}

pub fn collections() -> Vec<Collection> {
    vec![
        users(),
        doc_controls(),
        drawers(),
        orderable(),
        search_bar_test(),
        talks(),
        unauthorized_test(),
        array_fields(),
        blocks_fields(),
        checkbox_fields(),
        code_fields(),
        collapsible_fields(),
        date_fields(),
        email_fields(),
        group_fields(),
        join_fields(),
        join_posts(),
        json_fields(),
        number_fields(),
        password_fields(),
        point_fields(),
        radio_fields(),
        relationship_fields(),
        rich_text_fields(),
        row_fields(),
        select_fields(),
        slug_fields(),
        tabs_fields(),
        text_fields(),
        textarea_fields(),
        folders(),
        folder_items(),
        tags(),
        tag_items(),
        rubbish(),
        rubbish_with_drafts(),
        uploads(),
        upload_fields(),
        autosave(),
        versions_diff(),
        draft_versions(),
    ]
}
