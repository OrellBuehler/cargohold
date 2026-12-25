use cargohold::{Collection, Labels, rich_text};

// Not ported yet: collision: editor (lexicalEditor), lexical/collections/LexicalSlugFieldNameCollision/index.ts:18
pub fn lexical_slug_field_name_collision() -> Collection {
    Collection::new("collision")
        .labels(Labels::new(
            "Lexical Slug Field Name Collision",
            "Lexical Slug Field Name Collision",
        ))
        .field(rich_text("collision"))
        .versions(false)
}
