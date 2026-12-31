use cargohold::{
    BeforeChangeArgs, Document, Value, document,
    js::{Assign, Js, Map, Prop, add, from_entries, join_lists, pair, run},
    json,
};

fn note_of(item: Option<&Value>) -> Option<Value> {
    if item.prop("price").to_number() > 1.0 {
        item.prop("name").cloned()
    } else {
        None
    }
}

fn slug_of(item: Option<&Value>) -> Option<Value> {
    if item.prop("price").to_number() > 1.0 {
        return item.prop("name").cloned();
    }
    None
}

fn later(item: Option<&Value>) -> Option<Value> {
    if item.prop("price").to_number() > 1.0 {
        return item.prop("name").cloned();
    }
    None
}

pub fn missing_before_change(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "known",
                [
                    args.data.prop("vat").cloned(),
                    args.data.prop("missing").cloned(),
                    Some(Value::Null),
                    args.data.prop("name").cloned(),
                ]
                .into_iter()
                .flatten()
                .collect::<Value>(),
            )
            .with(
                "named",
                [
                    args.data.prop("vat").cloned(),
                    args.data.prop("missing").cloned(),
                    Some(Value::Null),
                ]
                .into_iter()
                .flatten()
                .collect::<Value>(),
            )
            .with(
                "typed",
                [
                    args.data.prop("vat").cloned(),
                    args.data.prop("missing").cloned(),
                    Some(Value::Null),
                ]
                .into_iter()
                .flatten()
                .collect::<Value>(),
            )
            .with(
                "both",
                json!([
                    args.data.prop("vat").cloned(),
                    args.data.prop("missing").cloned(),
                    null
                ])
                .list()
                .map(|items| {
                    items
                        .iter()
                        .filter(|own| !own.is_undefined() && !own.is_null())
                        .cloned()
                        .collect::<Value>()
                }),
            ),
    )
}

pub fn missing_before_change_2(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "notes",
                args.data.prop("items").list().map(|items| {
                    items
                        .iter()
                        .filter_map(|item| note_of(Some(item)))
                        .collect::<Value>()
                }),
            )
            .with(
                "slugs",
                args.data.prop("items").list().map(|items| {
                    items
                        .iter()
                        .filter_map(|item| slug_of(Some(item)))
                        .collect::<Value>()
                }),
            )
            .with(
                "counts",
                args.data
                    .prop("items")
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.prop("quantity").cloned())
                            .collect::<Value>()
                    })
                    .length(),
            ),
    )
}

pub fn missing_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    let names = {
        let mut items = Vec::new();
        for (item, at) in args
            .data
            .prop("items")
            .list()
            .into_iter()
            .flatten()
            .zip(0i64..)
        {
            if item.prop("id").is(1) {
                items.push(Value::from(format!("{} one", at)));
            } else if item.prop("id").is(2) {
            } else {
                items.push(Value::Null);
            }
        }
        Value::Array(items)
    };
    Some(
        Document::new()
            .with("names", &names)
            .with("count", names.length()),
    )
}

pub fn missing_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    let names = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .filter_map(|item| later(Some(item)))
            .collect::<Value>()
    });
    let notes = {
        let mut items = Vec::new();
        for item in args.data.prop("items").list().into_iter().flatten() {
            let own = later(Some(item));
            items.extend(if own.is_undefined() {
                None
            } else {
                Some(Value::from(Document::new().with("own", &own)))
            });
        }
        Value::Array(items)
    };
    Some(Document::new().with("names", &names).with("notes", &notes))
}

pub fn missing_before_change_5(args: BeforeChangeArgs) -> Option<Document> {
    let notes = from_entries(args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| Some(pair(item.prop("name"), item.prop("missing"))))
            .collect::<Value>()
    }));
    let own = from_entries(json!([
        pair("name", args.data.prop("name")),
        pair("missing", args.data.prop("missing")),
        ["nothing", null]
    ]));
    let is_missing = json!([
        notes.prop("a").is_undefined(),
        own.prop("missing").is_undefined(),
        own.prop("nothing").is_undefined()
    ]);
    Some(
        Document::new()
            .with("isMissing", &is_missing)
            .with("notes", &notes)
            .with("own", &own),
    )
}

pub fn missing_before_change_6(args: BeforeChangeArgs) -> Option<Document> {
    let notes = Map::new(args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| Some(pair(item.prop("name"), item.prop("missing"))))
            .collect::<Value>()
    }));
    let mut unknown: Option<Value> = Some(json!(0));
    for item in notes.entries().each().iter() {
        if item.prop(1).is_undefined() {
            unknown = Some(add(&unknown, item.prop(0).length()));
        }
    }
    Some(
        Document::new()
            .with("isMissing", notes.get("a").is_undefined())
            .with("has", notes.contains("a"))
            .with("names", notes.keys())
            .with("notes", notes.values())
            .with("unknown", &unknown),
    )
}

pub fn missing_before_change_7(args: BeforeChangeArgs) -> Option<Document> {
    let mut known = Map::default();
    let mut calls: Option<Value> = Some(json!(0));
    let notes = join_lists([
        args.data.prop("items").cloned(),
        args.data.prop("items").cloned(),
    ])
    .list()
    .map(|items| {
        items
            .iter()
            .map(|item| {
                run(|| {
                    let own = known.get(item.prop("name")).cloned();
                    if !own.is_undefined() {
                        return own;
                    }
                    calls = Some(add(&calls, 1));
                    let note = if item.prop("price").to_number() > 1.0 {
                        item.prop("name").cloned()
                    } else {
                        item.prop("missing").cloned()
                    };
                    known.set(item.prop("name"), &note);
                    note
                })
                .defined_or("none")
            })
            .collect::<Value>()
    });
    Some(
        Document::new()
            .with("notes", &notes)
            .with("calls", &calls)
            .with("size", known.len()),
    )
}

pub fn missing_before_change_8(args: BeforeChangeArgs) -> Option<Document> {
    let changes = Document::new()
        .with("name", args.data.prop("missing"))
        .with("vat", 5);
    Some(
        Document::new()
            .with("data", args.data.clone().with_all_of(&changes, &["name"]))
            .with(
                "own",
                Document::new()
                    .with_all(json!({ "size": 1, "vat": 2, "name": "none" }))
                    .with("size", args.data.prop("missing"))
                    .with("more", true),
            )
            .with(
                "copy",
                Document::new()
                    .with_all(json!({ "size": 1, "vat": 2, "name": "none" }))
                    .with_all_of(&changes, &["name"]),
            ),
    )
}

pub fn missing_before_change_9(args: BeforeChangeArgs) -> Option<Document> {
    let tag = args.data.prop("tags").prop(0).given_or("none");
    let source = args.data.prop("name").split("-");
    let rest = source.prop(1).given_or("none");
    let source_2 = json!([args.data.prop("name").cloned(), null]);
    Some(
        Document::new()
            .with("first", "a")
            .with("third", "c")
            .with("tag", &tag)
            .with("rest", &rest)
            .with("name", source_2.prop(0))
            .with("isFine", source_2.prop(1).is_null()),
    )
}

pub fn missing_before_change_10(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "none",
                args.data
                    .prop("missing")
                    .if_present(|value| value.includes("x")),
            )
            .with(
                "some",
                args.data
                    .prop("tags")
                    .if_present(|value| value.includes("x")),
            )
            .with(
                "certain",
                args.data
                    .prop("missing")
                    .if_present(|value| value.starts_with("x"))
                    .defined_or("unknown"),
            )
            .with(
                "isNo",
                args.data
                    .prop("missing")
                    .if_present(|value| value.starts_with("x"))
                    .is(false),
            )
            .with(
                "any",
                args.data
                    .prop("missing")
                    .if_present(|value| {
                        value
                            .list()
                            .is_some_and(|items| items.iter().any(|own| own.is("x")))
                    })
                    .defined_or("unknown"),
            )
            .with(
                "or",
                args.data
                    .prop("missing")
                    .if_present(|value| value.includes("x"))
                    .truthy_or(Value::Null),
            )
            .with(
                "deep",
                args.data
                    .prop("missing")
                    .prop("tags")
                    .if_present(|value| value.includes("x")),
            )
            .with(
                "last",
                args.data
                    .prop("items")
                    .prop(99)
                    .prop("name")
                    .if_present(|value| value.starts_with("a")),
            ),
    )
}

pub fn missing_before_change_11(args: BeforeChangeArgs) -> Option<Document> {
    let is_every = args.data.prop("missing").if_present(|value| {
        value
            .list()
            .is_some_and(|items| items.iter().all(|own| own.is("x")))
    });
    if args.data.prop("missing").includes("x") {
        return Some(document! { "a": 1 });
    }
    Some(
        Document::new()
            .with("isEvery", is_every.defined_or("unknown"))
            .with("isMissing", is_every.is_undefined())
            .with("isNot", !is_every.is_truthy()),
    )
}

pub fn missing_before_change_12(args: BeforeChangeArgs) -> Option<Document> {
    let is_either = args
        .data
        .prop("tags")
        .if_present(|value| value.includes("zz"))
        .truthy_or(
            args.data
                .prop("missing")
                .if_present(|value| value.includes("x")),
        );
    let is_both = args
        .data
        .prop("missing")
        .if_present(|value| value.includes("x"))
        .truthy_and(
            args.data
                .prop("tags")
                .if_present(|value| value.includes("x")),
        );
    Some(
        Document::new()
            .with("isEither", is_either.defined_or("unknown"))
            .with("isBoth", is_both.defined_or("unknown"))
            .with(
                "isNamed",
                args.data.prop("missing").includes("x") || args.data.prop("name").is("x"),
            )
            .with(
                "isOther",
                (!args.data.prop("missing").includes("x")).truthy_and(
                    args.data
                        .prop("tags")
                        .if_present(|value| value.includes("x")),
                ),
            )
            .with_all((!args.data.prop("missing").includes("x")).truthy_and(json!({ "more": 1 })))
            .with_all(
                args.data
                    .prop("missing")
                    .if_present(|value| value.includes("x"))
                    .truthy_and(json!({ "less": 1 })),
            ),
    )
}

pub fn missing_before_change_13(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "none",
                args.data
                    .prop("missing")
                    .if_present(|value| value.includes("x"))
                    .defined_or("unknown"),
            )
            .with(
                "isSame",
                args.data
                    .prop("missing")
                    .if_present(|value| value.includes("x"))
                    .is(args
                        .data
                        .prop("tags")
                        .if_present(|value| value.includes("zz"))),
            )
            .with(
                "chosen",
                if args.data.prop("missing").includes("x") {
                    Some(json!(1))
                } else {
                    Some(json!(2))
                },
            )
            .with("all", run(|| Some(Value::from(true))))
            .with(
                "open",
                run(|| {
                    args.data
                        .prop("missing")
                        .if_present(|value| value.includes("x"))
                        .to_json()
                })
                .defined_or("unknown"),
            )
            .with(
                "kept",
                args.data
                    .prop("items")
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .filter(|item| args.data.prop("missing").includes(item.prop("name")))
                            .cloned()
                            .collect::<Value>()
                    })
                    .length(),
            )
            .with(
                "flags",
                args.data.prop("items").list().map(|items| {
                    items
                        .iter()
                        .map(|item| {
                            args.data
                                .prop("missing")
                                .if_present(|value| value.includes(item.prop("name")))
                                .defined_or("unknown")
                        })
                        .collect::<Value>()
                }),
            ),
    )
}
