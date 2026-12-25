use cargohold::{Collection, rich_text};

// Not ported yet: lexical: editor (lexicalEditor), localization/collections/RichText/index.ts:14
pub fn rich_text_collection() -> Collection {
    Collection::new("richText")
        .field(rich_text("lexical").localized())
        .versions(false)
}
