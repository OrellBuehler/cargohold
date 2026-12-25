use cargohold::{
    Block, Collection, CollectionAdmin, CollectionVersions, FieldAdmin, Position, array, blocks,
    checkbox, date, document, group, number, relationship, rich_text, select, tab, tabs, text,
    textarea, unnamed_tab, upload,
};

// Not ported yet: content: editor (lexicalEditor), admin/collections/FullyFeatured.ts:42
pub fn fully_featured() -> Collection {
    Collection::new("fully-featured")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group("One")
                .list_searchable_fields(["title", "slug"]),
        )
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").required().localized())
        .field(
            text("slug")
                .unique()
                .admin(FieldAdmin::new().position(Position::Sidebar)),
        )
        .field(
            tabs()
                .tab(
                    unnamed_tab("Content")
                        .field(rich_text("content").localized())
                        .field(textarea("excerpt").localized().admin(
                            FieldAdmin::new().description("Short summary for list views and SEO"),
                        )),
                )
                .tab(
                    unnamed_tab("Media & Layout")
                        .field(upload("heroImage", "uploads"))
                        .field(
                            blocks("layout")
                                .localized()
                                .block(rich_text_block())
                                .block(image_block())
                                .block(cta_block())
                                .block(card_grid_block()),
                        ),
                )
                .tab(
                    unnamed_tab("Metadata")
                        .field(array("tags").field(text("tag").required()))
                        .field(relationship("relatedPosts", "posts").has_many(true))
                        .field(
                            select(
                                "category",
                                [
                                    ("news", "News"),
                                    ("blog", "Blog"),
                                    ("tutorial", "Tutorial"),
                                    ("case-study", "Case Study"),
                                ],
                            )
                            .localized(),
                        )
                        .field(
                            number("priority").min(1).max(10).admin(
                                FieldAdmin::new()
                                    .step(1)
                                    .description("Priority from 1 (lowest) to 10 (highest)"),
                            ),
                        ),
                )
                .tab(
                    tab("seo")
                        .label("SEO")
                        .field(text("metaTitle").localized())
                        .field(textarea("metaDescription").localized())
                        .field(upload("ogImage", "uploads"))
                        .field(checkbox("noIndex").default_value(false)),
                ),
        )
        .field(
            select(
                "status",
                [
                    ("draft", "Draft"),
                    ("published", "Published"),
                    ("archived", "Archived"),
                ],
            )
            .default_value("draft")
            .admin(FieldAdmin::new().position(Position::Sidebar)),
        )
        .field(
            checkbox("isFeatured")
                .default_value(false)
                .admin(FieldAdmin::new().position(Position::Sidebar)),
        )
        .field(
            date("publishedDate").admin(
                FieldAdmin::new()
                    .position(Position::Sidebar)
                    .date(document! { "pickerAppearance": "dayAndTime" }),
            ),
        )
        .field(
            relationship("authors", "users")
                .has_many(true)
                .admin(FieldAdmin::new().position(Position::Sidebar)),
        )
}

// Not ported yet: rich_text: editor (lexicalEditor), admin/collections/FullyFeatured.ts:73
fn rich_text_block() -> Block {
    Block::new("richTextBlock").field(rich_text("richText"))
}

fn image_block() -> Block {
    Block::new("imageBlock")
        .field(upload("image", "uploads").required())
        .field(text("caption").localized())
        .field(
            select(
                "size",
                [
                    ("small", "Small"),
                    ("medium", "Medium"),
                    ("fullWidth", "Full Width"),
                ],
            )
            .default_value("medium"),
        )
}

fn cta_block() -> Block {
    Block::new("ctaBlock")
        .field(text("heading").required().localized())
        .field(textarea("description").localized())
        .field(
            array("links")
                .field(text("label").required().localized())
                .field(text("url").required())
                .field(
                    select(
                        "style",
                        [
                            ("primary", "Primary"),
                            ("secondary", "Secondary"),
                            ("outline", "Outline"),
                        ],
                    )
                    .default_value("primary"),
                ),
        )
}

fn card_grid_block() -> Block {
    Block::new("cardGridBlock").field(
        array("cards")
            .min_rows(1)
            .max_rows(12)
            .field(text("title").required().localized())
            .field(textarea("description").localized())
            .field(upload("image", "uploads"))
            .field(
                group("link")
                    .field(text("label").localized())
                    .field(text("url")),
            ),
    )
}
