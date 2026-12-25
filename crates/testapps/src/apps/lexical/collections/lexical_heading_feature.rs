use cargohold::{Collection, Labels, rich_text};

// Not ported yet: rich_text: editor (lexicalEditor), lexical/collections/LexicalHeadingFeature/index.ts:17
pub fn lexical_heading_feature() -> Collection {
    Collection::new("lexical-heading-feature")
        .labels(Labels::new(
            "Lexical Heading Feature",
            "Lexical Heading Feature",
        ))
        .field(rich_text("richText"))
        .versions(false)
}
