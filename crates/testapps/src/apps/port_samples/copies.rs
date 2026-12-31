use cargohold::{
    BeforeChangeArgs, Document, Result, Value,
    js::{
        Append, Assign, Js, Map, Prop, Take, add, entries, from_entries, join_lists, objects_mut,
        parse_json, run, stringify, values_mut, without,
    },
    json,
};

fn with_tag(tags: Option<&Value>, tag: Option<&Value>) -> Option<Value> {
    let mut own: Option<Value> = Some(join_lists([tags.defined_or(json!([]))]));
    own.append(tag);
    own
}

fn renamed(item: Option<&Value>, name: Option<&Value>) -> Option<Value> {
    let mut own = Document::new().with_all(item);
    own.assign("name", name);
    Some(Value::from(own))
}

fn cheapest_first(items: Option<&Value>) -> Option<Value> {
    let mut own: Option<Value> = items.slice(None::<Value>, None::<Value>);
    own.rearrange(|list| {
        list.sorted(|a, b| a.prop("price").to_number() - b.prop("price").to_number())
    });
    own
}

fn numbered(items: Option<&Value>) -> Option<Value> {
    let mut position: Option<Value> = Some(json!(0));
    Some({
        let mut items_2 = Vec::new();
        for item in items.list().into_iter().flatten() {
            let mut own = Document::new().with_all(item).with("position", &position);
            position = Some(add(&position, 1));
            let value = format!(
                "{}: {}",
                own.prop("position").to_text(),
                own.prop("name").to_text()
            );
            own.assign("label", value);
            items_2.push(own.to_json().unwrap_or_default());
        }
        Value::Array(items_2)
    })
}

pub fn copies_before_change(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let source = parse_json(stringify(&args.data))?;
    let mut items: Option<Value> = source.prop("items").cloned();
    let mut tags: Option<Value> = source.prop("tags").cloned();
    items.rearrange(|list| {
        list.sorted(|a, b| a.prop("price").to_number() - b.prop("price").to_number())
    });
    items.assign_at(&["0", "isFirst"], true);
    tags.append("new");
    for item in objects_mut(items.as_mut()) {
        item.assign("seen", true);
    }
    Ok(Some(
        Document::new()
            .with("items", &items)
            .with("tags", &tags)
            .with("before", args.data.prop("items"))
            .with("old", args.data.prop("tags")),
    ))
}

pub fn copies_before_change_2(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let source = parse_json(stringify(&args.data))?;
    let mut tags: Option<Value> = source.prop("tags").cloned();
    let mut more: Option<Value> = source.prop("more").cloned();
    if !more.is_truthy() {
        more = Some(json!([]));
    }
    more.append(tags.length());
    tags = tags.list().map(|items| {
        items
            .iter()
            .filter(|tag| !tag.is("a"))
            .cloned()
            .collect::<Value>()
    });
    tags.append("z");
    Ok(Some(
        Document::new()
            .with("more", &more)
            .with("tags", &tags)
            .with("old", args.data.prop("tags")),
    ))
}

pub fn copies_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    let mut own = args.data.clone();
    own.assign(
        "tags",
        join_lists([
            args.data.prop("tags").defined_or(json!([])),
            Some(json!(["x"])),
        ]),
    );
    own.append_at(&["tags"], "y");
    let value = Some(Value::from(
        Document::new()
            .with_all(args.data.prop("meta"))
            .with("size", own.prop("tags").length()),
    ));
    own.assign("meta", value);
    let value = add(own.prop("meta").prop("size"), 1);
    own.assign_at(&["meta", "size"], value);
    Some(
        Document::new()
            .with("own", &own)
            .with("old", args.data.prop("tags")),
    )
}

pub fn copies_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    let mut by_name = Map::default();
    for item in args.data.prop("items").each().iter() {
        let mut own: Option<Value> = by_name
            .get(item.prop("name"))
            .defined_or(json!({ "count": 0, "total": 0 }));
        let value = add(own.prop("count"), 1);
        own.assign("count", value);
        let value = add(own.prop("total"), item.prop("price"));
        own.assign("total", value);
        by_name.set(item.prop("name"), &own);
    }
    Some(
        Document::new()
            .with("groups", from_entries(by_name.entries()))
            .with("items", args.data.prop("items")),
    )
}

pub fn copies_before_change_5(args: BeforeChangeArgs) -> Option<Document> {
    let mut own: Option<Value> = args.data.prop("items").cloned();
    for item in objects_mut(own.as_mut()) {
        let value = format!("{}!", item.prop("name").to_text());
        item.assign("name", value);
    }
    let value = with_tag(own.prop(0).prop("names"), Some(&Value::from("first")));
    own.assign_at(&["0", "names"], value);
    own.append(json!({ "id": 9, "name": "last", "price": 0 }));
    Some(
        Document::new()
            .with("own", &own)
            .with("items", args.data.prop("items")),
    )
}

pub fn copies_before_change_6(args: BeforeChangeArgs) -> Option<Document> {
    let mut own: Option<Value> = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| Some(Value::from(Document::new().with_all(item))))
            .collect::<Value>()
    });
    for (item, at) in objects_mut(own.as_mut()).zip(0i64..) {
        item.assign("at", at);
    }
    own.assign_at(&["0", "price"], 100);
    Some(
        Document::new()
            .with("own", &own)
            .with("items", args.data.prop("items")),
    )
}

pub fn copies_before_change_7(args: BeforeChangeArgs) -> Option<Document> {
    let mut meta: Option<Value> = args.data.prop("meta").cloned();
    meta = Some(Value::from(Document::new().with_all(&meta)));
    meta.assign("title", args.data.prop("name"));
    Some(args.data.with("content", Value::Null).with("meta", &meta))
}

pub fn copies_before_change_8(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = with_tag(args.data.prop("tags"), Some(&Value::from("one")));
    args.data.assign("tags", value);
    let value = with_tag(args.data.prop("tags"), Some(&Value::from("two")));
    args.data.assign("tags", value);
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                renamed(
                    Some(item),
                    item.prop("name").upper_case().to_json().as_ref(),
                )
            })
            .collect::<Value>()
    });
    args.data.assign("items", value);
    args.data.assign_at(&["items", "0", "isFirst"], true);
    Some(args.data)
}

pub fn copies_before_change_9(args: BeforeChangeArgs) -> Option<Document> {
    let sorted = cheapest_first(args.data.prop("items"));
    Some(
        Document::new()
            .with("cheapest", sorted.prop(0).prop("name"))
            .with(
                "sorted",
                sorted.list().map(|items| {
                    items
                        .iter()
                        .map(|item| item.prop("price").cloned())
                        .collect::<Value>()
                }),
            )
            .with("items", args.data.prop("items")),
    )
}

pub fn copies_before_change_10(args: BeforeChangeArgs) -> Option<Document> {
    let mut all: Option<Value> = numbered(args.data.prop("items"));
    let value = add(all.prop("0").prop("label"), "?");
    all.assign_at(&["0", "label"], value);
    Some(
        Document::new()
            .with("all", &all)
            .with("items", args.data.prop("items")),
    )
}

pub fn copies_before_change_11(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut own: Option<Value> = Some(parse_json(stringify(args.data.prop("content")))?);
    own.append_at(&["root", "children"], json!({ "type": "end" }));
    own.assign_at(&["root", "type"], "top");
    Ok(Some(
        Document::new()
            .with("own", &own)
            .with("content", args.data.prop("content")),
    ))
}

pub fn copies_before_change_12(args: BeforeChangeArgs) -> Option<Document> {
    let mut rest = without(&args.data, &["content", "items"]);
    rest.assign("name", "other");
    rest.shift_remove("password");
    Some(
        Document::new()
            .with("rest", &rest)
            .with("name", args.data.prop("name"))
            .with("count", args.data.prop("items").length())
            .with("type", args.data.prop("content").prop("root").prop("type")),
    )
}

pub fn copies_before_change_13(args: BeforeChangeArgs) -> Option<Document> {
    let mut first = Document::new().with_all(args.data.prop("items").prop(0));
    first.assign("name", "copy");
    let mut last = Document::new()
        .with_all(
            args.data
                .prop("items")
                .prop(args.data.prop("items").length().to_number() - 1.0),
        )
        .with_all(json!({ "isLast": true }));
    last.assign("name", "last");
    Some(
        Document::new()
            .with("first", &first)
            .with("last", &last)
            .with("items", args.data.prop("items")),
    )
}

pub fn copies_before_change_14(args: BeforeChangeArgs) -> Option<Document> {
    let mut totals: Option<Value> = run(|| {
        let mut all: Option<Value> = Some(json!({}));
        for item in args.data.prop("items").list().into_iter().flatten() {
            all = run(|| {
                let mut own: Option<Value> = all
                    .prop(&item.prop("name").to_text())
                    .defined_or(json!({ "ids": [], "sum": 0 }));
                let value = add(own.prop("sum"), item.prop("price"));
                own.assign("sum", value);
                own.append_at(&["ids"], item.prop("id"));
                all.assign(&item.prop("name").to_text(), &own);
                all
            });
        }
        all
    });
    for total in values_mut(&mut totals) {
        let value = ((total.prop("sum").to_number() * 10.0) + 0.5).floor() / 10.0;
        total.assign("sum", value);
    }
    Some(
        Document::new()
            .with("totals", &totals)
            .with("items", args.data.prop("items")),
    )
}

pub fn copies_before_change_15(args: BeforeChangeArgs) -> Option<Document> {
    let mut list: Option<Value> = args.data.prop("lines").cloned();
    if !list.is_array() {
        list = Some(json!([]));
    }
    list = Some(join_lists([list.clone(), Some(json!([{ "a": 3 }]))]));
    list.append(json!({ "a": 4 }));
    Some(
        Document::new()
            .with("list", &list)
            .with("lines", args.data.prop("lines").defined_or(Value::Null)),
    )
}

pub fn copies_before_change_16(mut args: BeforeChangeArgs) -> Option<Document> {
    for item in objects_mut(args.data.place_at(&["items"])) {
        let mut names: Option<Value> = if item.prop("names").is_truthy() {
            Some(join_lists([item.prop("names").cloned()]))
        } else {
            Some(json!([]))
        };
        names.append(item.prop("name"));
        item.assign("names", &names);
        item.rearrange_at(&["names"], |list| list.sorted_as_texts());
    }
    let value = args
        .data
        .prop("items")
        .prop(0)
        .prop("names")
        .prop(0)
        .cloned();
    args.data.assign("first", value);
    Some(args.data)
}

pub fn copies_before_change_17(mut args: BeforeChangeArgs) -> Option<Document> {
    let item_at = args
        .data
        .prop("items")
        .list()
        .and_then(|items| {
            items
                .iter()
                .position(|own| own.prop("price").to_number() > 1.0)
        })
        .map_or(-1, |at| at as i64);
    if args.data.prop("items").prop(item_at).is_truthy() {
        args.data
            .assign_at(&["items", &item_at.to_string(), "name"], "found");
        let value = with_tag(
            args.data.prop("items").prop(item_at).prop("names"),
            Some(&Value::from("found")),
        );
        args.data
            .assign_at(&["items", &item_at.to_string(), "names"], value);
    }
    Some(args.data)
}

pub fn copies_before_change_18(args: BeforeChangeArgs) -> Option<Document> {
    let mut chunks: Option<Value> = Some(json!([]));
    for item in args.data.prop("items").each().iter() {
        let last_at = (chunks.length().to_number() - 1.0).to_text();
        if chunks.prop(&last_at).is_truthy() && chunks.prop(&last_at).length().to_number() < 2.0 {
            chunks.append_at(&[&last_at], item);
        } else {
            chunks.append(json!([item.to_json()]));
        }
    }
    Some(Document::new().with("chunks", &chunks))
}

pub fn copies_before_change_19(args: BeforeChangeArgs) -> Option<Document> {
    let mut result = Document::new();
    for item in entries(&args.data).each().iter() {
        if item.prop(1).is_array() {
            result.assign(
                &item.prop(0).to_text(),
                join_lists([item.prop(1).cloned()]).reversed(),
            );
        }
    }
    result.append_at(&["tags"], "end");
    Some(
        Document::new()
            .with("result", &result)
            .with("tags", args.data.prop("tags")),
    )
}

pub fn copies_before_change_20(args: BeforeChangeArgs) -> Option<Document> {
    let mut one = Document::new()
        .with_all(json!({ "flags": { "a": true }, "list": [1] }))
        .with(
            "flags",
            Document::new()
                .with_all(json!({ "a": true }))
                .with("b", true),
        );
    one.assign_at(&["flags", "a"], false);
    let value = one.prop("list").concat(2);
    one.assign("list", value);
    one.append_at(&["list"], 3);
    Some(
        Document::new()
            .with("base", json!({ "flags": { "a": true }, "list": [1] }))
            .with("one", &one)
            .with("name", args.data.prop("name")),
    )
}

pub fn copies_before_change_21(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut lines: Option<Value> = args.data.prop("lines").defined_or(json!([]));
    lines = lines.list().map(|items| {
        items
            .iter()
            .filter(|line| line.prop("a").to_number() > 1.0)
            .cloned()
            .collect::<Value>()
    });
    lines.append(json!({ "a": 4 }));
    args.data.assign("lines", &lines);
    Some(args.data)
}

pub fn copies_before_change_22(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut lines: Option<Value> = args.data.prop("lines").cloned();
    if !lines.is_array() {
        lines = Some(json!([]));
    }
    lines.append(json!({ "a": 4 }));
    args.data.assign("lines", &lines);
    Some(args.data)
}

pub fn copies_before_change_23(args: BeforeChangeArgs) -> Option<Document> {
    let mut tags: Option<Value> = args.data.prop("tags").cloned();
    if tags.length().to_number() > 3.0 {
        tags = tags.join(" ").split(" ");
    }
    tags.rearrange(|list| list.sorted_as_texts());
    Some(args.data.with("content", Value::Null).with("tags", &tags))
}

pub fn copies_before_change_24(args: BeforeChangeArgs) -> Option<Document> {
    let mut meta: Option<Value> = args.data.prop("meta").cloned();
    if !meta.is_truthy() {
        meta = Some(json!({}));
    }
    meta.assign("size", args.data.prop("items").length());
    Some(args.data.with("content", Value::Null).with("meta", &meta))
}

pub fn copies_before_change_25(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut current: Option<Value> = args.data.prop("items").prop(0).cloned();
    current.assign("seen", true);
    args.data.assign_at(&["items", "0"], &current);
    if args.data.prop("items").length().to_number() > 2.0 {
        current = Some(json!({ "name": "many" }));
    }
    Some(
        Document::new()
            .with("items", args.data.prop("items"))
            .with("current", &current),
    )
}

pub fn copies_before_change_26(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut history: Option<Value> = args.original_doc.prop("tags").defined_or(json!([]));
    history.append(args.data.prop("name"));
    history = history.slice(-3, None::<Value>);
    args.data.assign("history", &history);
    Some(args.data)
}

pub fn copies_before_change_27(args: BeforeChangeArgs) -> Option<Document> {
    let first = args.data.prop("items").prop(0);
    let list = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .zip(0i64..)
            .map(|(item, at)| {
                Some(Value::from(
                    Document::new()
                        .with("name", item.prop("name"))
                        .with("isMain", item.is(first))
                        .with("isFirst", args.data.prop("items").index_of(item).is(0))
                        .with("isOwn", item.is(args.data.prop("items").prop(at))),
                ))
            })
            .collect::<Value>()
    });
    Some(Document::new().with("list", &list))
}

pub fn copies_before_change_28(args: BeforeChangeArgs) -> Option<Document> {
    let tag = args.data.prop("tags").at(-1);
    Some(
        Document::new()
            .with(
                "tags",
                args.data.prop("tags").list().map(|items| {
                    items
                        .iter()
                        .zip(0i64..)
                        .filter(|&(own, at)| {
                            !own.is(&tag) && args.data.prop("tags").index_of(own).is(at)
                        })
                        .map(|(own, _)| own)
                        .cloned()
                        .collect::<Value>()
                }),
            )
            .with(
                "items",
                args.data.prop("items").list().map(|items| {
                    items
                        .iter()
                        .filter(|item| {
                            !item.is(args.data.prop("items").prop(0))
                                && item.prop("name").is_truthy()
                        })
                        .cloned()
                        .collect::<Value>()
                }),
            ),
    )
}

pub fn copies_before_change_29(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut best: Option<Value> = Some(Value::Null);
    for item in objects_mut(args.data.place_at(&["items"])) {
        let value =
            item.prop("price").to_number() * item.prop("quantity").defined_or(1).to_number();
        item.assign("sum", value);
        if !best.is_truthy() || item.prop("sum").kept_number().is_above(best.prop("sum")) {
            best = item.to_json();
        }
    }
    Some(
        Document::new()
            .with("best", best.prop("name"))
            .with("sum", best.prop("sum"))
            .with("items", args.data.prop("items")),
    )
}

pub fn copies_before_change_30(mut args: BeforeChangeArgs) -> Option<Document> {
    let names = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| item.prop("name").cloned())
            .collect::<Value>()
    });
    let count = args.data.prop("items").length();
    let cheap = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .filter(|item| item.prop("price").to_number() < 3.0)
            .cloned()
            .collect::<Value>()
    });
    let source = args.data.prop("items").prop(0).cloned();
    for (item, at) in objects_mut(args.data.place_at(&["items"])).zip(0i64..) {
        item.assign("name", at.to_string());
    }
    args.data
        .append_at(&["items"], json!({ "id": 7, "name": "new" }));
    Some(
        Document::new()
            .with("names", &names)
            .with("count", count)
            .with("name", source.prop("name"))
            .with("cheap", cheap.length())
            .with("items", args.data.prop("items")),
    )
}
