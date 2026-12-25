use cargohold::{Autosave, Collection, CollectionVersions, Drafts, Labels, rich_text};

// Not ported yet: rich_text: editor (lexicalEditor), lexical/collections/LexicalLinkFeature/index.ts:29
pub fn lexical_link_feature() -> Collection {
    Collection::new("lexical-link-feature")
        .labels(Labels::new("Lexical Link Feature", "Lexical Link Feature"))
        .field(rich_text("richText"))
        .versions(false)
}

// Not ported yet: rich_text: editor (lexicalEditor), lexical/collections/LexicalLinkFeature/index.ts:29
pub fn lexical_link_feature_autosave() -> Collection {
    Collection::new("lexical-link-feature-autosave")
        .labels(Labels::new("Lexical Link Feature", "Lexical Link Feature"))
        .field(rich_text("richText"))
        .versions(
            CollectionVersions::new().drafts(Drafts::new().autosave(Autosave {
                interval: Some(8000),
                ..Autosave::default()
            })),
        )
}
