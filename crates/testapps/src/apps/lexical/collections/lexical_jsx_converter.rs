use cargohold::{Collection, rich_text};

// Not ported yet: rich_text: editor (lexicalEditor), lexical/collections/LexicalJSXConverter/index.ts:13
pub fn lexical_jsx_converter() -> Collection {
    Collection::new("lexical-jsx-converter")
        .field(rich_text("richText"))
        .versions(false)
}
