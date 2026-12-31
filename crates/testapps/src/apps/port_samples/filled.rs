use cargohold::{
    BeforeChangeArgs, Document, Value, document,
    js::{Append, Assign, Js, Prop, add, entries, join_lists, run},
    json,
};

fn collect(node: Option<&Value>, path: Option<&Value>, found: &mut Option<Value>) {
    if node.is_array() {
        for child in node.each().iter() {
            collect(Some(child), path, found);
        }
        return;
    }
    if !node.is_truthy() || node.type_of() != "object" {
        return;
    }
    if node.prop("type").is_truthy() {
        found.append(
            Document::new()
                .with("path", path)
                .with("type", node.prop("type").to_text()),
        );
    }
    for item in entries(node).each().iter() {
        collect(
            item.prop(1),
            Some(&Value::from(format!(
                "{}.{}",
                path.to_text(),
                item.prop(0).to_text()
            ))),
            found,
        );
    }
}

fn change_all(node: Option<&Value>, own: &mut Document) -> Option<Value> {
    if node.is_array() {
        return node.list().map(|items| {
            items
                .iter()
                .map(|child| change_all(Some(child), own))
                .collect::<Value>()
        });
    }
    if !node.is_truthy() || node.type_of() != "object" {
        return node.cloned();
    }
    let mut record: Option<Value> = node.cloned();
    for item in entries(&record).each().iter() {
        let next = if item.prop(0).is("text") {
            run(|| {
                if !item.prop(1).to_text().is(own.prop("from")) {
                    return item.prop(1).cloned();
                }
                let value = add(own.prop("count"), 1);
                own.assign("count", value);
                own.prop("to").cloned()
            })
        } else {
            change_all(item.prop(1), own)
        };
        record = if next.is(record.prop(&item.prop(0).to_text())) {
            record.clone()
        } else {
            Some(Value::from(
                Document::new()
                    .with_all(&record)
                    .with(&item.prop(0).to_text(), &next),
            ))
        };
    }
    record
}

fn measure(node: Option<&Value>, sizes: &mut Document, depth: Option<&Value>) {
    let depth = depth.given_or(0);
    let value = add(sizes.prop("all"), 1);
    sizes.assign("all", value);
    if depth.is_above(sizes.prop("deepest")) {
        sizes.assign("deepest", &depth);
    }
    for child in node.prop("children").defined_or(json!([])).each().iter() {
        measure(Some(child), sizes, Some(&add(&depth, 1)));
    }
}

fn number_of(value: Option<&Value>) -> Option<Value> {
    if value.type_of() == "number" {
        return value.cloned();
    }
    if value.is_truthy() && value.type_of() == "object" && value.has("price") {
        return value.prop("price").to_number().to_json();
    }
    Some(Value::Null)
}

fn name_of(item: Option<&Value>) -> Option<Value> {
    if item.prop("name").is_truthy() {
        Some(Value::from(item.prop("name").to_text()))
    } else {
        Some(Value::Null)
    }
}

pub fn filled_before_change(args: BeforeChangeArgs) -> Option<Document> {
    let mut found: Option<Value> = Some(json!([]));
    collect(
        args.data.prop("content"),
        Some(&Value::from("content")),
        &mut found,
    );
    collect(
        args.data.prop("items"),
        Some(&Value::from("items")),
        &mut found,
    );
    Some(
        Document::new()
            .with("found", &found)
            .with("count", found.length()),
    )
}

pub fn filled_before_change_2(args: BeforeChangeArgs) -> Option<Document> {
    let mut own = document! { "from": "world", "to": "moon", "count": 0 };
    let next = change_all(args.data.prop("content"), &mut own);
    Some(
        Document::new()
            .with("next", &next)
            .with("count", own.prop("count")),
    )
}

pub fn filled_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    let mut sizes = document! { "deepest": 0, "all": 0 };
    measure(args.data.prop("content").prop("root"), &mut sizes, None);
    measure(
        args.data.prop("content").prop("root"),
        &mut sizes,
        Some(&json!(1)),
    );
    Some(sizes)
}

pub fn filled_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new().with(
            "numbers",
            join_lists([
                args.data.prop("items").cloned(),
                Some(json!([3, "x", null])),
            ])
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|item| number_of(Some(item)))
                    .collect::<Value>()
            })
            .list()
            .map(|items| {
                items
                    .iter()
                    .filter(|own| !own.is_null())
                    .cloned()
                    .collect::<Value>()
            }),
        ),
    )
}

pub fn filled_before_change_5(args: BeforeChangeArgs) -> Option<Document> {
    let names = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| name_of(Some(item)))
            .collect::<Value>()
    });
    Some(
        Document::new()
            .with(
                "names",
                names.list().map(|items| {
                    items
                        .iter()
                        .filter(|name| !name.is_null())
                        .cloned()
                        .collect::<Value>()
                }),
            )
            .with(
                "missing",
                names
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .filter(|name| name.is_null())
                            .cloned()
                            .collect::<Value>()
                    })
                    .length(),
            ),
    )
}

pub fn filled_before_change_6(args: BeforeChangeArgs) -> Option<Document> {
    let groups = {
        let mut items = Vec::new();
        for item in args.data.prop("items").list().into_iter().flatten() {
            let mut found: Option<Value> = Some(json!([]));
            collect(args.data.prop("content"), item.prop("name"), &mut found);
            items.push(found.length().to_json().unwrap_or_default());
        }
        Value::Array(items)
    };
    Some(Document::new().with("groups", &groups))
}
