use cargohold::{Collection, CollectionVersions, Drafts, array, rich_text, text};

// Not ported yet: rich_text: editor (lexicalEditor), lexical/collections/LexicalAutosave/index.ts:35
pub fn lexical_autosave() -> Collection {
    Collection::new("lexical-autosave")
        .versions(CollectionVersions::new().drafts(Drafts::new().autosave(true)))
        .field(text("title"))
        .field(array("cta").field(rich_text("richText")))
}
