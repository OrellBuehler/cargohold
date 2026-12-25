use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{Append, Assign, Js, Prop, add, entries, join_lists, pattern},
    json,
};

pub fn recursion_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    fn depth(n: Option<&Value>) -> Option<Value> {
        if n.to_number() <= 0.0 {
            Some(json!(0))
        } else {
            Some(add(1, depth((n.to_number() - 1.0).to_json().as_ref())))
        }
    }
    args.data.assign("depth", depth(Some(&json!(3))));
    Some(args.data)
}

pub fn recursion_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    fn extract_text(node: Option<&Value>) -> Option<Value> {
        if !node.is_truthy() {
            return Some(Value::from(""));
        }
        if node.prop("text").is_truthy() {
            return node.prop("text").cloned();
        }
        if node.prop("children").is_array() {
            return node
                .prop("children")
                .list()
                .map(|items| {
                    items
                        .iter()
                        .map(|item| extract_text(Some(item)))
                        .collect::<Value>()
                })
                .join(" ")
                .to_json();
        }
        Some(Value::from(""))
    }
    let value = extract_text(args.data.prop("content").prop("root")).slice(0, 200);
    args.data.assign("excerpt", value);
    let value = extract_text(args.data.prop("content").prop("root"))
        .split(pattern!(r"\s+"))
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_truthy())
                .cloned()
                .collect::<Value>()
        })
        .length();
    args.data.assign("words", value);
    Some(args.data)
}

pub fn recursion_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    fn walk(ids: &mut Option<Value>, nodes: Option<&Value>) {
        for node in nodes.truthy_or(json!([])).list().into_iter().flatten() {
            ids.append(node.prop("type"));
            if node.prop("children").is_truthy() {
                walk(ids, node.prop("children"));
            }
        }
    }
    let mut ids: Option<Value> = Some(json!([]));
    walk(
        &mut ids,
        args.data.prop("content").prop("root").prop("children"),
    );
    args.data.assign("types", &ids);
    Some(args.data)
}

pub fn recursion_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    fn visit(count: &mut Option<Value>, node: Option<&Value>) {
        *count = Some(add(&count, 1));
        for child in node.prop("children").list().into_iter().flatten() {
            visit(count, Some(child));
        }
    }
    let mut count: Option<Value> = Some(json!(0));
    visit(&mut count, args.data.prop("content").prop("root"));
    args.data.assign("count", &count);
    Some(args.data)
}

pub fn recursion_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    fn flatten(nodes: Option<&Value>, level: Option<&Value>) -> Option<Value> {
        let level = level.defined_or(0);
        nodes
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|node| {
                        Some(join_lists([
                            Some(json!([Some(Value::from(
                                Document::new()
                                    .with("type", node.prop("type"))
                                    .with("level", &level)
                            ))])),
                            flatten(
                                node.prop("children").defined_or(json!([])).as_ref(),
                                Some(&add(&level, 1)),
                            ),
                        ]))
                    })
                    .collect::<Value>()
            })
            .flat()
    }
    let value = flatten(
        args.data.prop("content").prop("root").prop("children"),
        None,
    );
    args.data.assign("flat", value);
    Some(args.data)
}

pub fn recursion_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    fn strip(value: Option<&Value>) -> Option<Value> {
        if value.is_array() {
            return value.list().map(|items| {
                items
                    .iter()
                    .map(|item| strip(Some(item)))
                    .collect::<Value>()
            });
        }
        if value.is_truthy() && value.type_of() == "object" {
            let mut result = Document::new();
            for item in entries(value).list().into_iter().flatten() {
                if item.prop(0).is("price") {
                    continue;
                }
                result.assign(&item.prop(0).to_text(), strip(item.prop(1)));
            }
            return Some(Value::from(result));
        }
        value.cloned()
    }
    let value = strip(args.data.prop("items"));
    args.data.assign("items", value);
    Some(args.data)
}

pub fn recursion_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    fn count(seen: &mut Document, type_: Option<&Value>, children: Option<&Value>) {
        let value = add(seen.prop(&type_.to_text()).truthy_or(0), 1);
        seen.assign(&type_.to_text(), value);
        if children.is_truthy() {
            for item in children.list().into_iter().flatten() {
                count(seen, item.prop("type"), item.prop("children"));
            }
        }
    }
    let mut seen = Document::new();
    count(
        &mut seen,
        args.data.prop("content").prop("root").prop("type"),
        args.data.prop("content").prop("root").prop("children"),
    );
    args.data.assign("seen", &seen);
    Some(args.data)
}

pub fn recursion_before_change_8(mut args: BeforeChangeArgs) -> Option<Document> {
    fn factorial(n: Option<&Value>) -> Option<Value> {
        if n.to_number() <= 1.0 {
            return Some(json!(1));
        }
        (n.to_number() * factorial((n.to_number() - 1.0).to_json().as_ref()).to_number()).to_json()
    }
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(Document::new().with_all(item).with(
                    "value",
                    factorial(item.prop("quantity").truthy_or(1).as_ref()),
                )))
            })
            .collect::<Value>()
    });
    args.data.assign("items", value);
    Some(args.data)
}

pub fn recursion_before_change_9(mut args: BeforeChangeArgs) -> Option<Document> {
    fn find_block(nodes: Option<&Value>, type_: Option<&Value>) -> Option<Value> {
        for node in nodes.list().into_iter().flatten() {
            if node.prop("type").is(type_) {
                return node.to_json();
            }
            let found = find_block(node.prop("children").truthy_or(json!([])).as_ref(), type_);
            if found.is_truthy() {
                return found;
            }
        }
        Some(Value::Null)
    }
    let value = find_block(
        args.data.prop("content").prop("root").prop("children"),
        Some(&Value::from("item")),
    );
    args.data.assign("block", value);
    let value = find_block(
        args.data.prop("content").prop("root").prop("children"),
        Some(&Value::from("zz")),
    );
    args.data.assign("none", value);
    Some(args.data)
}
