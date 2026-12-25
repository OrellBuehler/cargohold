use cargohold::{Block, rich_text, select};

// Not ported yet: content: editor (lexicalEditor), src/blocks/Banner/config.ts:27
pub fn banner() -> Block {
    Block::new("banner")
        .field(
            select(
                "style",
                [
                    ("info", "Info"),
                    ("warning", "Warning"),
                    ("error", "Error"),
                    ("success", "Success"),
                ],
            )
            .default_value("info")
            .required(),
        )
        .field(rich_text("content").without_label().required())
        .interface_name("BannerBlock")
}
