use cargohold::{Collection, rich_text};

// Not ported yet: lexical_editor: editor (lexicalEditor), lexical/collections/LexicalObjectReferenceBug/index.ts:20
pub fn lexical_object_reference_bug_collection() -> Collection {
    Collection::new("lexicalObjectReferenceBug")
        .field(rich_text("lexicalDefault"))
        .field(rich_text("lexicalEditor"))
        .versions(false)
}
