use cargohold::{Collection, array, group, rich_text, text};

// Not ported yet: rich_text1: editor (lexicalEditor), access-control/collections/Regression-2/index.ts:15
// Not ported yet: rich_text2: editor (lexicalEditor), access-control/collections/Regression-2/index.ts:33
pub fn regression2() -> Collection {
    Collection::new("regression2")
        .field(
            group("group")
                .field(rich_text("richText1"))
                .field(text("text")),
        )
        .field(
            array("array")
                .update_access(|_| false)
                .field(rich_text("richText2")),
        )
        .versions(false)
}
