use std::collections::HashMap;

use cargohold_contracts::{
    Document, DocumentRef, Editor, NodeHook, NodeHookArgs, NodeHooks, NodeStage, PathSegment, Req,
    Result, RichTextArgs, Value,
};
use cargohold_fields::js::{is_truthy, to_text};
use indexmap::IndexMap;

use super::state::Place;

pub(super) type NodePath = Vec<usize>;
pub(super) type NodeIds = IndexMap<String, NodePath>;

pub(super) fn each<'a>(value: &'a Document, visit: &mut dyn FnMut(&'a Document, &[usize])) {
    fn walk<'a>(
        nodes: Option<&'a Value>,
        path: &mut NodePath,
        visit: &mut dyn FnMut(&'a Document, &[usize]),
    ) {
        let nodes = nodes.and_then(Value::as_array).into_iter().flatten();
        for (index, node) in nodes.enumerate() {
            let Some(node) = node.as_object() else {
                continue;
            };
            path.push(index);
            visit(node, path);
            walk(node.get("children"), path, visit);
            path.pop();
        }
    }
    let root = value.get("root").and_then(|root| root.get("children"));
    walk(root, &mut Vec::new(), visit);
}

pub(super) fn segments(path: &[usize]) -> impl Iterator<Item = PathSegment> {
    let below = path
        .iter()
        .flat_map(|index| ["children".into(), (*index).into()]);
    [PathSegment::from("root")].into_iter().chain(below)
}

pub(super) fn at<'a>(value: &'a Document, path: &[usize]) -> Option<&'a Document> {
    let mut node = value.get("root")?;
    for index in path {
        node = node.get("children")?.get(index)?;
    }
    node.as_object()
}

fn id(node: &Document) -> Option<&Value> {
    let own = node.get("id").filter(|id| is_truthy(Some(id)));
    let inner = || node.get("fields")?.get("id");
    own.or_else(inner).filter(|id| is_truthy(Some(id)))
}

pub(super) fn ids(value: Option<&Document>) -> NodeIds {
    let mut ids = NodeIds::new();
    if let Some(value) = value {
        each(value, &mut |node, path| {
            if let Some(id) = id(node) {
                ids.insert(to_text(id), path.to_vec());
            }
        });
    }
    ids
}

pub(super) struct Known<'a> {
    value: Option<&'a Document>,
    ids: NodeIds,
}

impl<'a> Known<'a> {
    pub fn new(value: Option<&'a Value>) -> Self {
        let value = value.and_then(Value::as_object);
        Self {
            value,
            ids: ids(value),
        }
    }

    pub fn node(&self, id: &str) -> Option<&'a Document> {
        at(self.value?, self.ids.get(id)?)
    }

    pub fn fields(&self, id: &str) -> DocumentRef {
        let fields = self.node(id).and_then(|node| node.get("fields"));
        let fields = fields.and_then(Value::as_object).cloned();
        fields.unwrap_or_default().into()
    }
}

pub(super) fn node_type(node: &Document) -> &str {
    node.get("type").and_then(Value::as_str).unwrap_or_default()
}

pub(super) fn hooks_of<'a>(hooks: Option<&'a NodeHooks>, node: &Document) -> &'a [NodeHook] {
    let hooks = hooks.and_then(|hooks| hooks.get(node_type(node)));
    hooks.map(Vec::as_slice).unwrap_or_default()
}

pub(super) fn skips_nested(editor: &Editor) -> bool {
    let hooks = editor.node_hooks(NodeStage::BeforeValidate);
    hooks.is_none_or(HashMap::is_empty)
}

pub(super) async fn run(hooks: &[NodeHook], place: &Place, args: NodeHookArgs) -> Result<()> {
    for hook in hooks {
        let node = place.read(Document::clone);
        let node = hook
            .call(NodeHookArgs {
                node,
                ..args.clone()
            })
            .await?;
        if let Some(node) = node {
            place.change(|current| *current = node);
        }
    }
    Ok(())
}

pub(super) fn hook_args(req: &Req, args: &RichTextArgs) -> NodeHookArgs {
    NodeHookArgs {
        node: Document::new(),
        req: req.clone(),
        operation: args.operation,
        path: args.path.clone(),
        schema_path: args.schema_path.clone(),
        original_node: None,
        previous_node: None,
        node_with_locales: None,
        current_depth: args.current_depth,
        depth: args.depth,
        draft: args.draft,
        find_many: args.find_many,
        flatten_locales: args.flatten_locales,
        locale: args.locale.clone(),
        fallback_locale: args.fallback_locale.clone(),
        populate: args.populate.clone(),
        override_access: args.override_access,
        show_hidden_fields: args.show_hidden_fields,
        skip_validation: args.skip_validation,
        trigger_hooks: args.trigger_hooks,
    }
}
