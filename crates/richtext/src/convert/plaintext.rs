use std::collections::HashMap;

use cargohold_contracts::{Document, SyncFunction, Value};
use cargohold_fields::js::{is_truthy, to_text};

use super::{block_type, kind};
use crate::check::has_text;

pub type PlaintextConverter = SyncFunction<PlaintextArgs, String>;

#[derive(Clone, Debug)]
pub struct PlaintextArgs {
    pub node: Document,
    pub child_index: usize,
    pub converters: PlaintextConverters,
}

impl PlaintextArgs {
    pub fn children(&self) -> String {
        self.converters.convert_below(&self.node).concat()
    }

    pub fn nodes_to_plaintext(&self, nodes: &[Value]) -> Vec<String> {
        self.converters.convert(nodes)
    }
}

#[derive(Clone, Debug, Default)]
pub struct PlaintextConverters {
    nodes: HashMap<String, PlaintextConverter>,
    blocks: HashMap<String, PlaintextConverter>,
    inline_blocks: HashMap<String, PlaintextConverter>,
}

macro_rules! converters {
    ($($name:ident -> $list:ident)+) => {
        $(pub fn $name(
            mut self,
            kind: impl Into<String>,
            converter: impl Fn(PlaintextArgs) -> String + Send + Sync + 'static,
        ) -> Self {
            self.$list.insert(kind.into(), SyncFunction::new(converter));
            self
        })+
    };
}

impl PlaintextConverters {
    converters! {
        node -> nodes
        block -> blocks
        inline_block -> inline_blocks
    }

    fn own(&self, node: &Document) -> Option<&PlaintextConverter> {
        match kind(node) {
            "block" => self.blocks.get(block_type(node)),
            "inlineBlock" => self.inline_blocks.get(block_type(node)),
            kind => self.nodes.get(kind),
        }
    }

    fn convert_below(&self, node: &Document) -> Vec<String> {
        let children = node.get("children").and_then(Value::as_array);
        self.convert(children.map_or(&[], Vec::as_slice))
    }

    fn convert(&self, nodes: &[Value]) -> Vec<String> {
        let mut parts: Vec<String> = Vec::new();
        for (child_index, node) in nodes.iter().enumerate() {
            let Some(node) = node.as_object() else {
                continue;
            };
            if let Some(converter) = self.own(node) {
                let text = converter.call(PlaintextArgs {
                    node: node.clone(),
                    child_index,
                    converters: self.clone(),
                });
                parts.extend(Some(text).filter(|text| !text.is_empty()));
                continue;
            }
            let has_text = !parts.is_empty();
            match kind(node) {
                "paragraph" | "heading" | "list" | "table" if has_text => parts.push("\n\n".into()),
                "listitem" | "tablerow" if has_text => parts.push("\n".into()),
                "tablecell" if has_text => parts.push(" | ".into()),
                "paragraph" | "heading" | "list" | "table" | "listitem" | "tablerow"
                | "tablecell" => {}
                "linebreak" => parts.push("\n".into()),
                "tab" => parts.push("\t".into()),
                _ => {
                    let text = node.get("text").filter(|text| is_truthy(Some(text)));
                    parts.extend(text.map(to_text));
                }
            }
            parts.extend(self.convert_below(node));
        }
        parts
    }
}

pub fn to_plaintext(data: &Value, converters: &PlaintextConverters) -> String {
    if !has_text(Some(data)) {
        return String::new();
    }
    let root = data.get("root").and_then(Value::as_object);
    root.map(|root| converters.convert_below(root).concat())
        .unwrap_or_default()
}
