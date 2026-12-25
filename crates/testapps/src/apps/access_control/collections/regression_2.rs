use cargohold::{Collection, array, group, rich_text, richtext::lexical, text};

pub fn regression2() -> Collection {
    Collection::new("regression2")
        .field(
            group("group")
                .field(rich_text("richText1").editor(lexical()))
                .field(text("text")),
        )
        .field(
            array("array")
                .update_access(|_| false)
                .field(rich_text("richText2").editor(lexical())),
        )
        .versions(false)
}
