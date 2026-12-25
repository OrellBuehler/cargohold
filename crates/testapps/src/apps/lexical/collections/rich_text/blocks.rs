use cargohold::{Block, relationship, rich_text, richtext::lexical, select, text, upload};

pub fn text_block() -> Block {
    Block::new("textRequired").field(text("text").required())
}

pub fn upload_and_rich_text_block() -> Block {
    Block::new("uploadAndRichText")
        .field(upload("upload", "uploads").required())
        .field(rich_text("richText").editor(lexical()))
}

pub fn relationship_block() -> Block {
    Block::new("relationshipBlock").field(relationship("rel", "uploads").required())
}

pub fn select_field_block() -> Block {
    Block::new("select").field(select(
        "select",
        [
            ("option1", "Option 1"),
            ("option2", "Option 2"),
            ("option3", "Option 3"),
            ("option4", "Option 4"),
            ("option5", "Option 5"),
        ],
    ))
}
