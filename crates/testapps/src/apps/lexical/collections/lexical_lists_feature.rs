use cargohold::{Collection, Labels, rich_text};

// Not ported yet: only_ordered_list: editor (lexicalEditor), lexical/collections/LexicalListsFeature/index.ts:24
pub fn lexical_lists_feature() -> Collection {
    Collection::new("lexical-lists-features")
        .labels(Labels::new(
            "Lexical Lists Features",
            "Lexical Lists Features",
        ))
        .field(rich_text("onlyOrderedList"))
        .versions(false)
}
