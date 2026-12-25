use std::{collections::HashMap, sync::Arc};

use cargohold_contracts::{
    BoxFuture, Document, Function, Id, IntoFunction, Load, Req, Result, Select, Value, js_number,
    js_number_to_string,
};
use cargohold_fields::js::is_truthy;
use tracing::error;

use super::{block_type, html_nodes::built_in, kind};
use crate::check::has_text;

pub type HtmlConverter = Function<HtmlArgs, String>;
pub type HtmlPopulate = Function<HtmlPopulateArgs, Option<Document>>;

#[derive(Clone, Debug)]
pub struct HtmlPopulateArgs {
    pub collection: String,
    pub id: Id,
    pub select: Option<Select>,
}

#[derive(Clone, Debug)]
pub struct HtmlConverters {
    has_defaults: bool,
    nodes: HashMap<String, HtmlConverter>,
    blocks: HashMap<String, HtmlConverter>,
    inline_blocks: HashMap<String, HtmlConverter>,
    unknown: Option<HtmlConverter>,
}

impl Default for HtmlConverters {
    fn default() -> Self {
        Self {
            has_defaults: true,
            ..Self::without_defaults()
        }
    }
}

macro_rules! converters {
    ($($name:ident -> $list:ident)+) => {
        $(pub fn $name<M>(
            mut self,
            kind: impl Into<String>,
            converter: impl IntoFunction<HtmlArgs, String, M>,
        ) -> Self {
            self.$list.insert(kind.into(), converter.into_function());
            self
        })+
    };
}

impl HtmlConverters {
    pub fn without_defaults() -> Self {
        Self {
            has_defaults: false,
            nodes: HashMap::new(),
            blocks: HashMap::new(),
            inline_blocks: HashMap::new(),
            unknown: None,
        }
    }

    converters! {
        node -> nodes
        block -> blocks
        inline_block -> inline_blocks
    }

    pub fn unknown<M>(mut self, converter: impl IntoFunction<HtmlArgs, String, M>) -> Self {
        self.unknown = Some(converter.into_function());
        self
    }

    fn own(&self, node: &Document) -> Option<&HtmlConverter> {
        let (list, name) = match kind(node) {
            "block" => (&self.blocks, block_type(node)),
            "inlineBlock" => (&self.inline_blocks, block_type(node)),
            kind => (&self.nodes, kind),
        };
        let own = list.get(name);
        if own.is_none() && self.unknown.is_none() && matches!(kind(node), "block" | "inlineBlock")
        {
            error!("found the block {name} in rich text, but no HTML converter for it");
        }
        own
    }
}

#[derive(Clone, Debug, Default)]
pub struct HtmlOptions {
    pub class_name: Option<String>,
    pub converters: HtmlConverters,
    pub disable_container: bool,
    pub disable_indent: bool,
    pub disable_text_align: bool,
    pub populate: Option<HtmlPopulate>,
}

#[derive(Clone, Debug)]
pub struct ParentNode {
    pub node: Document,
    pub parent: Option<Arc<Self>>,
}

#[derive(Clone, Copy)]
pub(super) struct Up<'a> {
    pub node: &'a Document,
    pub up: Option<&'a Self>,
}

impl Up<'_> {
    fn to_parent(self) -> Arc<ParentNode> {
        Arc::new(ParentNode {
            node: self.node.clone(),
            parent: self.up.map(|up| up.to_parent()),
        })
    }
}

#[derive(Clone, Debug)]
pub struct HtmlArgs {
    pub node: Document,
    pub child_index: usize,
    pub parent: Arc<ParentNode>,
    pub css: String,
    pub dir_attribute: String,
    pub style_attribute: String,
    options: Arc<HtmlOptions>,
}

impl HtmlArgs {
    pub async fn children(&self) -> String {
        let children = self.node.get("children").and_then(Value::as_array);
        self.nodes_to_html(children.map_or(&[], Vec::as_slice))
            .await
            .concat()
    }

    pub async fn nodes_to_html(&self, nodes: &[Value]) -> Vec<String> {
        let mut parents = Vec::new();
        let mut next = Some(&self.parent);
        while let Some(parent) = next {
            parents.push(&parent.node);
            next = parent.parent.as_ref();
        }
        self.below(&parents, None, nodes).await
    }

    fn below<'a>(
        &'a self,
        parents: &'a [&'a Document],
        up: Option<&'a Up<'a>>,
        nodes: &'a [Value],
    ) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async move {
            match parents.split_last() {
                Some((node, parents)) => {
                    let up = Up { node, up };
                    self.below(parents, Some(&up), nodes).await
                }
                None => {
                    let up = Up {
                        node: &self.node,
                        up,
                    };
                    convert(&self.options, nodes, &up).await
                }
            }
        })
    }

    pub async fn populate(&self, args: HtmlPopulateArgs) -> Result<Option<Document>> {
        match &self.options.populate {
            Some(populate) => populate.call(args).await,
            None => Ok(None),
        }
    }
}

pub(super) struct Style {
    pub css: String,
    pub dir: String,
    pub style: String,
}

impl Style {
    fn of(node: &Document, options: &HtmlOptions) -> Self {
        let text = |name: &str| node.get(name).and_then(Value::as_str);
        let mut css = String::new();
        if !options.disable_text_align
            && let Some(align @ ("center" | "end" | "justify" | "left" | "right" | "start")) =
                text("format")
        {
            css += &format!("text-align: {align};");
        }
        let indent = node.get("indent");
        if !options.disable_indent && is_truthy(indent) && kind(node) != "listitem" {
            let indent = indent.map_or(f64::NAN, cargohold_fields::js::to_number);
            let width = js_number_to_string(indent * 40.0);
            css += &format!("padding-inline-start: {width}px;");
        }
        Self {
            dir: match text("direction") {
                Some(direction @ ("ltr" | "rtl")) => format!(" dir=\"{direction}\""),
                _ => String::new(),
            },
            style: match css.as_str() {
                "" => String::new(),
                css => format!(" style=\"{css}\""),
            },
            css,
        }
    }
}

async fn convert_node(
    options: &Arc<HtmlOptions>,
    node: &Document,
    child_index: usize,
    up: &Up<'_>,
) -> Result<Option<String>> {
    let style = Style::of(node, options);
    let converters = &options.converters;
    let own = converters.own(node);
    if own.is_none() && converters.has_defaults {
        let up = Up { node, up: Some(up) };
        if let Some(html) = built_in(options, &up, &style).await? {
            return Ok(html);
        }
    }
    let Some(converter) = own.or(converters.unknown.as_ref()) else {
        return Ok(Some("<span>unknown node</span>".into()));
    };
    let args = HtmlArgs {
        node: node.clone(),
        child_index,
        parent: up.to_parent(),
        css: style.css,
        dir_attribute: style.dir,
        style_attribute: style.style,
        options: options.clone(),
    };
    converter.call(args).await.map(Some)
}

pub(super) fn convert<'a>(
    options: &'a Arc<HtmlOptions>,
    nodes: &'a [Value],
    up: &'a Up<'a>,
) -> BoxFuture<'a, Vec<String>> {
    Box::pin(async move {
        let mut parts = Vec::new();
        for (index, node) in nodes.iter().enumerate() {
            let Some(node) = node.as_object() else {
                continue;
            };
            match convert_node(options, node, index, up).await {
                Ok(html) => parts.extend(html.filter(|html| !html.is_empty())),
                Err(error) => error!("could not convert a {} node to HTML: {error}", kind(node)),
            }
        }
        parts
    })
}

pub async fn to_html(data: &Value, options: HtmlOptions) -> String {
    let options = Arc::new(options);
    let root = data.get("root").and_then(Value::as_object);
    let children = root.and_then(|root| root.get("children")?.as_array());
    let mut html = String::new();
    if let (true, Some(node), Some(children)) = (has_text(Some(data)), root, children) {
        let up = Up { node, up: None };
        html = convert(&options, children, &up).await.concat();
    }
    if options.disable_container {
        return html;
    }
    let class_name = options.class_name.as_deref().unwrap_or("payload-richtext");
    format!("<div class=\"{class_name}\">{html}</div>")
}

pub fn populate_from(req: &Req, load: Load) -> HtmlPopulate {
    let req = req.clone();
    HtmlPopulate::new(move |args: HtmlPopulateArgs| {
        let req = req.clone();
        let current_depth = load.current_depth.unwrap_or(0);
        let depth = load.depth.unwrap_or(0);
        let load = Load {
            collection: args.collection,
            id: args.id,
            current_depth: Some(current_depth + 1),
            select: args.select,
            ..load.clone()
        };
        async move {
            if depth == 0 || current_depth > depth {
                return Ok(None);
            }
            req.data_loader.load(&req, load).await
        }
    })
}

pub(super) fn number_text(value: f64) -> String {
    cargohold_fields::js::to_text(&js_number(value))
}
