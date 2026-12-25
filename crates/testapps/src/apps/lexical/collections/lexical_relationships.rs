use cargohold::{Collection, CollectionVersions, rich_text};

// Not ported yet: rich_text: editor (lexicalEditor), lexical/collections/LexicalRelationships/index.ts:23
// Not ported yet: rich_text2: editor (lexicalEditor), lexical/collections/LexicalRelationships/index.ts:38
// Not ported yet: rich_text3: editor (lexicalEditor), lexical/collections/LexicalRelationships/index.ts:45
// Not ported yet: rich_text_localized: editor (lexicalEditor), lexical/collections/LexicalRelationships/index.ts:58
pub fn lexical_relationships_fields() -> Collection {
    Collection::new("lexical-relationship-fields")
        .read_access(|_| true)
        .versions(CollectionVersions::new().drafts(true))
        .field(rich_text("richText"))
        .field(rich_text("richText2"))
        .field(rich_text("richText3"))
        .field(rich_text("richTextLocalized").localized())
}
