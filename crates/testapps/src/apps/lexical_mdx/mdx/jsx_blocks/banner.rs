use cargohold::{
    Block, BlockJsx, JsxExport, JsxExportArgs, JsxImportArgs, Result, rich_text,
    richtext::{blocks_feature, lexical, tree_view_feature},
    select,
};

use super::{inline_code, picked};

fn banner_jsx() -> BlockJsx {
    BlockJsx::new()
        .import(|args: JsxImportArgs| -> Result<_> {
            let mut fields = picked(&args.props, &["type"]);
            let content = args.markdown_to_lexical.call(args.children)?;
            fields.insert("content".into(), content);
            Ok(Some(fields))
        })
        .export(|args: JsxExportArgs| -> Result<_> {
            let content = args.fields.get("content").cloned().unwrap_or_default();
            Ok(Some(JsxExport::Tag {
                children: Some(args.lexical_to_markdown.call(content)?),
                props: picked(&args.fields, &["type"]),
            }))
        })
}

pub fn banner_block() -> Block {
    Block::new("Banner")
        .jsx(banner_jsx())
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
