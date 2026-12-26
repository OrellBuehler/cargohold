use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{
        Append, Assign, Js, Map, Prop, Set, Take, add, entries, from_entries, join_lists, keys,
        objects_mut, recode, sum_of, values, without,
    },
    json,
};

pub fn changes_before_change(args: BeforeChangeArgs) -> Option<Document> {
    let mut rest = without(&args.data, &["internal"]);
    rest.shift_remove("password");
    Some(rest)
}

pub fn changes_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("tags")
        .list()
        .map(|items| {
            items
                .iter()
                .map(|tag| tag.trimmed().lower_case().to_json())
                .collect::<Value>()
        })
        .list()
        .map(|items| {
            items
                .iter()
                .zip(0i64..)
                .filter(|&(tag, index)| items.index_of(tag).is(index))
                .map(|(tag, _)| tag)
                .cloned()
                .collect::<Value>()
        });
    args.data.assign("tags", value);
    Some(args.data)
}

pub fn changes_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .zip(0i64..)
            .map(|(line, index)| {
                Some(Value::from(
                    Document::new()
                        .with_all(line)
                        .with("position", (index as f64) + 1.0),
                ))
            })
            .collect::<Value>()
    });
    args.data.assign("lines", value);
    let mut price: Option<Value> = Some(json!(0));
    for (item, index) in args
        .data
        .prop("items")
        .list()
        .into_iter()
        .flatten()
        .zip(0i64..)
    {
        price = Some(add(
            &price,
            item.prop("price").to_number() * ((index as f64) + 1.0),
        ));
    }
    args.data.assign("price", &price);
    Some(args.data)
}

pub fn changes_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut items = args.data.prop("items").cloned();
    for (item, index) in objects_mut(items.as_mut()).zip(0i64..) {
        let value = (item.prop("price").to_number() * item.prop("quantity").to_number())
            * sum_of(1, args.data.prop("vat"));
        item.assign("total", value);
        item.assign("position", index);
    }
    args.data.assign("items", items);
    for line in objects_mut(args.data.place_at(&["lines"])) {
        line.assign("checked", true);
    }
    Some(args.data)
}

pub fn changes_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut seen = Set::default();
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .filter(|item| {
                if seen.contains(item.prop("id")) {
                    return false;
                }
                seen.add(item.prop("id"));
                true
            })
            .cloned()
            .collect::<Value>()
    });
    args.data.assign("items", value);
    args.data.assign("seen", seen.values());
    args.data.assign("has", seen.contains(1));
    args.data.assign("size", seen.len());
    Some(args.data)
}

pub fn changes_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(format!(
                    "{} ({})",
                    item.prop("name").to_text(),
                    item.prop("price").to_text()
                )))
            })
            .collect::<Value>()
    });
    args.data.assign("labels", value);
    let value = args
        .data
        .prop("items")
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item| item.prop("names").truthy_or(json!([])))
                .collect::<Value>()
        })
        .flat()
        .sorted(|a, b| {
            if a.length().is_below(b.length()) {
                return -1.0;
            }
            if a.length().is_above(b.length()) {
                return 1.0;
            }
            0.0
        });
    args.data.assign("names", value);
    let value = args.data.prop("items").at(-1).prop("name").cloned();
    args.data.assign("first", value);
    let value = args
        .data
        .prop("items")
        .list()
        .and_then(|items| {
            items
                .iter()
                .position(|item| item.prop("isMain").is_truthy())
        })
        .map_or(-1, |at| at as i64);
    args.data.assign("at", value);
    Some(args.data)
}

pub fn changes_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut totals = Map::default();
    let others = args.data.prop("items").slice(1, None::<Value>);
    for item in others.list().into_iter().flatten() {
        let value = add(
            totals.get(item.prop("name")).truthy_or(0),
            item.prop("quantity"),
        );
        totals.set(item.prop("name"), value);
    }
    let value = args.data.prop("items").prop(0).cloned();
    args.data.assign("first", value);
    args.data.assign("size", totals.len());
    args.data.assign("totals", from_entries(totals.entries()));
    args.data.assign("keys", totals.keys());
    args.data.assign("sums", totals.values());
    args.data.assign("pairs", totals.entries());
    Some(args.data)
}

pub fn changes_before_change_8(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut by_name = Document::new();
    for item in args.data.prop("items").list().into_iter().flatten() {
        let value = by_name
            .prop(&item.prop("name").to_text())
            .truthy_or(json!([]));
        by_name.assign(&item.prop("name").to_text(), value);
        by_name.append_at(&[&item.prop("name").to_text()], item.prop("id"));
    }
    args.data.assign("byName", &by_name);
    let value = args.data.prop("items").list().is_some_and(|items| {
        items
            .iter()
            .zip(0i64..)
            .any(|(item_2, index_2)| item_2.prop("id").is(index_2))
    });
    args.data.assign("some", value);
    let value = args.data.prop("items").list().is_some_and(|items| {
        items
            .iter()
            .all(|item_2| item_2.prop("price").to_number() > 0.0)
    });
    args.data.assign("every", value);
    let value = args
        .data
        .prop("items")
        .list()
        .and_then(|items| {
            items
                .iter()
                .rfind(|item_2| item_2.prop("price").to_number() > 1.0)
        })
        .cloned();
    args.data.assign("last", value);
    let value = args
        .data
        .prop("items")
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|item_2| item_2.prop("price").to_number() > 1.0)
                .cloned()
                .collect::<Value>()
        })
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item_2| item_2.prop("price").cloned())
                .collect::<Value>()
        })
        .sorted(|a, b| b.to_number() - a.to_number());
    args.data.assign("big", value);
    let value = join_lists([args.data.prop("tags").cloned()]).reversed();
    args.data.assign("reversed", value);
    let value = recode(args.data.prop("name"), "utf8", "base64");
    args.data.assign("text", value);
    let value = recode(args.data.prop("text"), "base64", "utf8");
    args.data.assign("back", value);
    Some(args.data)
}

pub fn changes_before_change_9(args: BeforeChangeArgs) -> Option<Document> {
    let mut copy = args.data.clone();
    copy.splice_at(&["items"], 0, 0, json!([{ "name": "new" }]));
    copy.append_at(&["items"], json!({ "name": "end" }));
    copy.rearrange_at(&["items"], |list| list.reversed());
    copy.rearrange_at(&["tags"], |list| list.sorted_as_texts());
    copy.assign("a", 1);
    copy.assign("b", args.data.prop("name"));
    copy.assign(
        "short",
        entries(args.data.prop("items").prop(0))
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|item| {
                        Some(Value::from(format!(
                            "{}={}",
                            item.prop(0).to_text(),
                            item.prop(1).to_text()
                        )))
                    })
                    .collect::<Value>()
            }),
    );
    copy.assign(
        "nested",
        args.data
            .prop("items")
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|item| item.prop("names").cloned())
                    .collect::<Value>()
            })
            .flat(),
    );
    Some(copy)
}

pub fn changes_before_change_10(args: BeforeChangeArgs) -> Option<Document> {
    let keys_2 = keys(&args.data);
    let values_2 = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| Some(values(item)))
            .collect::<Value>()
    });
    let entries = entries(args.data.prop("items").prop(0));
    let other = keys(args.data.prop("items").prop(0));
    let mut add_2: Option<Value> = Some(add(args.data.prop("vat"), 1));
    add_2 = Some(add(&add_2, args.data.prop("vat")));
    Some(
        Document::new()
            .with("keys", &keys_2)
            .with("values", &values_2)
            .with("entries", &entries)
            .with("other", &other)
            .with("add", &add_2)
            .with("sum", sum_of(1, args.data.prop("vat")) * 2.0),
    )
}

pub fn changes_before_change_11(args: BeforeChangeArgs) -> Option<Document> {
    let copy = args.data.clone().with("name", "other");
    let mut parts: Option<Value> = Some(json!([]));
    for tag in args.data.prop("tags").list().into_iter().flatten() {
        let part = copy.clone().with("tag", tag);
        parts.append(add(part.prop("tag"), part.prop("name")));
    }
    let source = args.data.clone();
    let mut names: Option<Value> = source
        .prop("items")
        .prop(0)
        .prop("names")
        .truthy_or(json!([]));
    names.append("new");
    if args.data.prop("vat").to_number() > 1.0 {
        return Some(args.data.clone().with("parts", &parts));
    }
    Some(
        args.data
            .clone()
            .with("parts", &parts)
            .with("names", &names)
            .with("name", copy.prop("name"))
            .with(
                "both",
                json!([
                    Some(Value::from(copy.clone())),
                    Some(Value::from(copy.clone().with("vat", 1)))
                ]),
            ),
    )
}

pub fn changes_before_change_12(args: BeforeChangeArgs) -> Option<Document> {
    let mut conditions: Option<Value> = Some(json!([{ "isPublic": { "equals": true } }]));
    if args.data.prop("name").is_truthy() {
        conditions.append(Document::new().with(
            "author",
            Document::new().with("equals", args.data.prop("name").or_null()),
        ));
    }
    conditions.append_all(args.data.prop("tags").list().map(|items| {
        items
            .iter()
            .map(|tag| {
                Some(Value::from(
                    Document::new().with("tags", Document::new().with("contains", tag)),
                ))
            })
            .collect::<Value>()
    }));
    let own = Document::new().with(
        "tenant",
        Document::new().with(
            "in",
            args.data
                .prop("items")
                .list()
                .map(|items| {
                    items
                        .iter()
                        .map(|item| item.prop("id").cloned())
                        .collect::<Value>()
                })
                .or_null(),
        ),
    );
    Some(
        Document::new()
            .with("all", own.clone().with("or", &conditions))
            .with(
                "some",
                Document::new().with(
                    "and",
                    join_lists([Some(json!([own.to_json()])), conditions.clone()]),
                ),
            ),
    )
}
