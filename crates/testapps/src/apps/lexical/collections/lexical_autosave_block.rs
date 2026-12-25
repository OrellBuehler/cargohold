use cargohold::{Autosave, Collection, CollectionVersions, Drafts, rich_text};

// Not ported yet: content: editor (lexicalEditor), lexical/collections/LexicalAutosaveBlock/index.ts:20
pub fn lexical_autosave_block() -> Collection {
    Collection::new("lexical-autosave-block")
        .versions(
            CollectionVersions::new().drafts(Drafts::new().autosave(Autosave {
                interval: Some(100),
                ..Autosave::default()
            })),
        )
        .field(rich_text("content"))
}
