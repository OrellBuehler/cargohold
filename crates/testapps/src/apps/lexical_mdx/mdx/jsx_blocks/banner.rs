use cargohold::{
    Block, rich_text,
    richtext::{blocks_feature, lexical, tree_view_feature},
    select,
};

use crate::apps::lexical_mdx::mdx::jsx_blocks::inline_code;

// Not ported yet: jsx, lexical-mdx/mdx/jsxBlocks/banner.ts:10
pub fn banner_block() -> Block {
    Block::new("Banner")
        .field(
            select(
                "type",
                [
                    ("success", "Success"),
                    ("info", "Info"),
                    ("warning", "Warning"),
                ],
            )
            .default_value("info"),
        )
        .field(rich_text("content").editor(lexical().features_with(|args| {
            let mut features = args.default_features;
            features.extend([
                tree_view_feature(),
                blocks_feature()
                    .inline_block(inline_code::inline_code_block())
                    .into(),
            ]);
            features
        })))
}
