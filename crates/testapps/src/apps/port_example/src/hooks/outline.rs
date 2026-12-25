use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{Append, Assign, Js, Prop, add},
    json,
};

pub fn outline(mut args: BeforeChangeArgs) -> Option<Document> {
    fn text_of(node: Option<&Value>) -> Option<Value> {
        if node.prop("text").is_truthy() {
            return node.prop("text").cloned();
        }
        node.prop("children")
            .defined_or(json!([]))
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|item| text_of(Some(item)))
                    .collect::<Value>()
            })
            .join("")
            .to_json()
    }
    fn visit(headings: &mut Option<Value>, nodes: Option<&Value>, level: Option<&Value>) {
        let level = level.defined_or(0);
        for node in nodes.defined_or(json!([])).list().into_iter().flatten() {
            if node.prop("type").is("heading") {
                headings.append(
                    Document::new()
                        .with("level", &level)
                        .with("text", text_of(Some(node))),
                );
                continue;
            }
            visit(headings, node.prop("children"), Some(&add(&level, 1)));
        }
    }
    let mut headings: Option<Value> = Some(json!([]));
    visit(
        &mut headings,
        args.data.prop("content").prop("root").prop("children"),
        None,
    );
    args.data.assign("headings", &headings);
    Some(args.data)
}
