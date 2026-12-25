mod html;
mod html_field;
mod html_nodes;
mod plaintext;

use cargohold_contracts::{Document, Value};

pub use html::{
    HtmlArgs, HtmlConverter, HtmlConverters, HtmlOptions, HtmlPopulate, HtmlPopulateArgs,
    ParentNode, populate_from, to_html,
};
pub use html_field::{HtmlField, html_field};
pub use plaintext::{PlaintextArgs, PlaintextConverter, PlaintextConverters, to_plaintext};

fn kind(node: &Document) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or_default()
}

fn block_type(node: &Document) -> &str {
    let slug = node
        .get("fields")
        .and_then(|fields| fields.get("blockType"));
    slug.and_then(Value::as_str).unwrap_or_default()
}
