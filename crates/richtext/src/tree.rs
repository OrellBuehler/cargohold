use cargohold_contracts::{Document, Value};

fn children_mut(node: &mut Document) -> Option<&mut Vec<Value>> {
    node.get_mut("children")?.as_array_mut()
}

fn walk_mut(nodes: &mut [Value], visit: &mut dyn FnMut(&mut Document)) {
    for node in nodes.iter_mut().filter_map(Value::as_object_mut) {
        visit(node);
        if let Some(children) = children_mut(node) {
            walk_mut(children, visit);
        }
    }
}

pub(crate) fn each_node_mut(value: &mut Value, visit: &mut dyn FnMut(&mut Document)) {
    let root = value.get_mut("root").and_then(Value::as_object_mut);
    if let Some(children) = root.and_then(children_mut) {
        walk_mut(children, visit);
    }
}
