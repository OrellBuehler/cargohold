use cargohold::{Collection, CollectionAdmin, FieldAdmin, rich_text, text};

// Not ported yet: lexical_blocks_sub_localized: editor (lexicalEditor), lexical/collections/LexicalLocalized/index.ts:29
// Not ported yet: lexical_blocks_localized: editor (lexicalEditor), lexical/collections/LexicalLocalized/index.ts:77
pub fn lexical_localized_fields() -> Collection {
    Collection::new("lexical-localized-fields")
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .list_searchable_fields(["title"]),
        )
        .read_access(|_| true)
        .field(text("title").required().localized())
        .field(rich_text("lexicalBlocksSubLocalized").admin(
            FieldAdmin::new().description("Non-localized field with localized block subfields"),
        ))
        .field(
            rich_text("lexicalBlocksLocalized")
                .admin(
                    FieldAdmin::new().description("Localized field with localized block subfields"),
                )
                .localized(),
        )
        .versions(false)
}
