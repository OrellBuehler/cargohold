use std::sync::LazyLock;

use cargohold::{
    BeforeChangeArgs, Document, Value, document,
    js::{
        Assign, Js, Prop, Set, add, entries, from_entries, iso_date, join_lists, keys, largest,
        numbers, pattern, run, smallest, time_of, to_int32, values,
    },
    json,
};

fn prices() -> &'static Value {
    static PRICES: LazyLock<Value> = LazyLock::new(|| json!({ "a": 2.5, "b": 10, "two words": 0 }));
    &PRICES
}

fn levels() -> &'static Value {
    static LEVELS: LazyLock<Value> = LazyLock::new(|| {
        json!([
            { "name": "low", "from": 0, "tags": [] },
            { "name": "mid", "from": 3, "tags": ["m"] },
            { "name": "high", "from": 11, "tags": ["h", "hh"] },
        ])
    });
    &LEVELS
}

fn nested() -> &'static Value {
    static NESTED: LazyLock<Value> = LazyLock::new(|| {
        json!({
            "texts": {
                "de": { "hello": "Hallo {name}" },
                "en": { "hello": "Hello {name}" },
            },
            "empty": "",
            "zero": 0,
            "none": null,
        })
    });
    &NESTED
}

fn pairs() -> &'static Value {
    static PAIRS: LazyLock<Value> = LazyLock::new(|| json!([["a", 1], ["b", 2]]));
    &PAIRS
}

fn prices_left() -> &'static Value {
    static PRICES_LEFT: LazyLock<Value> = LazyLock::new(|| json!({ "b": 10, "two words": 0 }));
    &PRICES_LEFT
}

pub fn known_before_change(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with("upper", "Tr🚚 ".upper_case())
            .with("index", "Tr🚚 ".index_of("🚚"))
            .with("last", "Tr🚚 ".at(-1))
            .with("part", "Tr🚚 ".substring(1, 4))
            .with("trimmed", "Tr🚚 ".trimmed().length())
            .with("split", Js::split(&"Tr🚚 ", "r"))
            .with("code", "Tr🚚 ".char_code_at(2))
            .with("point", "Tr🚚 ".code_point_at(2))
            .with("has", "Tr🚚 ".includes("r"))
            .with("repeated", "Tr🚚 ".repeated(2).length())
            .with(
                "joined",
                format!("Tr🚚 {}5", args.data.prop("name").to_text()),
            )
            .with("padded", "x".pad_start(5, "Tr🚚 "))
            .with("empty", 0)
            .with("isEmpty", true)
            .with("or", "Tr🚚 ")
            .with("nullish", "")
            .with("none", "none"),
    )
}

pub fn known_before_change_2(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "prices",
                args.data.prop("items").list().map(|items| {
                    items
                        .iter()
                        .map(|item| prices().prop(&item.prop("name").to_text()).defined_or(-1))
                        .collect::<Value>()
                }),
            )
            .with(
                "known",
                args.data
                    .prop("items")
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .filter(|item| prices().has(&item.prop("name").to_text()))
                            .cloned()
                            .collect::<Value>()
                    })
                    .length(),
            )
            .with(
                "listed",
                args.data.prop("items").list().map(|items| {
                    items
                        .iter()
                        .map(|item| json!(["b", "a", "x"]).index_of(item.prop("name")).to_json())
                        .collect::<Value>()
                }),
            )
            .with(
                "isListed",
                args.data.prop("items").list().is_some_and(|items| {
                    items.iter().all(|item| {
                        ["b", "a", "x"]
                            .iter()
                            .any(|item_2| item.prop("name").is(item_2))
                    })
                }),
            )
            .with("spaced", 0)
            .with("keys", keys(prices()))
            .with("values", values(prices()))
            .with("count", keys(prices()).length())
            .with(
                "entries",
                entries(prices()).list().map(|items| {
                    items
                        .iter()
                        .filter(|item| item.prop(1).to_number() > 0.0)
                        .cloned()
                        .collect::<Value>()
                }),
            )
            .with("most", largest(numbers(values(prices()))))
            .with("left", prices_left())
            .with("a", 2.5)
            .with("total", 12.5),
    )
}

pub fn known_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "levels",
                args.data.prop("items").list().map(|items| {
                    items
                        .iter()
                        .map(|item| {
                            join_lists([levels().to_json()])
                                .reversed()
                                .list()
                                .and_then(|items| {
                                    items.iter().find(|level| {
                                        item.prop("price").is_at_least(level.prop("from"))
                                    })
                                })
                                .defined_or(levels().prop(0))
                                .prop("name")
                                .cloned()
                        })
                        .collect::<Value>()
                }),
            )
            .with(
                "tags",
                args.data
                    .prop("items")
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|item| {
                                join_lists([levels().to_json()])
                                    .reversed()
                                    .list()
                                    .and_then(|items| {
                                        items.iter().find(|level| {
                                            item.prop("price").is_at_least(level.prop("from"))
                                        })
                                    })
                                    .defined_or(levels().prop(0))
                                    .prop("tags")
                                    .cloned()
                            })
                            .collect::<Value>()
                    })
                    .flat(),
            )
            .with(
                "names",
                levels()
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|level| level.prop("name").cloned())
                            .collect::<Value>()
                    })
                    .join(","),
            )
            .with(
                "from",
                levels()
                    .list()
                    .and_then(|items| {
                        items.iter().find(|level| {
                            level
                                .prop("name")
                                .is(args.data.prop("tags").prop(1).trimmed())
                        })
                    })
                    .prop("from"),
            )
            .with("second", levels().prop(1).prop("tags").prop(0))
            .with("beyond", levels().prop(9).prop("name"))
            .with(
                "computed",
                levels()
                    .prop(args.data.prop("items").length().to_number() - 1.0)
                    .prop("name"),
            )
            .with(
                "withTags",
                levels()
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .filter(|level| level.prop("tags").length().is_truthy())
                            .cloned()
                            .collect::<Value>()
                    })
                    .length(),
            )
            .with(
                "sizes",
                levels().list().map(|items| {
                    items
                        .iter()
                        .map(|level| level.prop("tags").length().to_json())
                        .collect::<Value>()
                }),
            )
            .with(
                "all",
                levels()
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|level| level.prop("tags").cloned())
                            .collect::<Value>()
                    })
                    .flat(),
            ),
    )
}

pub fn known_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "german",
                nested()
                    .prop("texts")
                    .prop("de")
                    .defined_or(nested().prop("texts").prop("en"))
                    .prop("hello")
                    .replaced("{name}", args.data.prop("name")),
            )
            .with(
                "other",
                "Hello {name}".replaced("{name}", args.data.prop("name")),
            )
            .with("pairs", from_entries(pairs()))
            .with(
                "pair",
                pairs()
                    .list()
                    .and_then(|items| {
                        items.iter().find(|item| {
                            item.prop(0)
                                .is(args.data.prop("items").prop(0).prop("name"))
                        })
                    })
                    .prop(1),
            )
            .with(
                "sum",
                run(|| {
                    let mut sum: Option<Value> = args.data.prop("items").length().to_json();
                    for item in pairs().list().into_iter().flatten() {
                        sum = run(|| Some(add(&sum, item.prop(1))));
                    }
                    sum
                }),
            )
            .with("first", "b")
            .with("others", json!(["a", "x"]))
            .with("upper", json!(["B", "A", "X"]))
            .with(
                "upperAt",
                json!(["B", "A", "X"])
                    .prop(args.data.prop("items").length().to_number() % 3.0)
                    .cloned(),
            )
            .with(
                "sorted",
                join_lists([Some(json!(["b", "a", "x"]))]).sorted_as_texts(),
            )
            .with(
                "reversed",
                join_lists([Some(json!(["b", "a", "x"]))])
                    .reversed()
                    .join(""),
            )
            .with("slice", json!(["b", "a", "x"]).slice(1, None::<Value>))
            .with(
                "spread",
                Document::new()
                    .with_all(prices())
                    .with("b", args.data.prop("items").length()),
            ),
    )
}

pub fn known_before_change_5(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "rules",
                json!([
                    pattern!("^[a-z]$").test(args.data.prop("name")),
                    (pattern!("ü", "i").test(args.data.prop("name")))
                ]),
            )
            .with(
                "found",
                format!("{}a1b22", args.data.prop("name").to_text()).found(pattern!(r"\d+", "g")),
            )
            .with(
                "replaced",
                format!("{}12", args.data.prop("name").to_text())
                    .replaced_with(pattern!(r"\d", "g"), |found| {
                        (found.group(0).to_number() * 2.0).to_text()
                    }),
            )
            .with(
                "until",
                iso_date(time_of(
                    time_of(args.data.prop("start")) + (2.0 * 86400000.0),
                )),
            )
            .with("days", (12.0 * 86400000.0) / 86400000.0)
            .with(
                "isMore",
                args.data.prop("items").length().to_number() > 12.0,
            )
            .with(
                "limit",
                smallest([12.0, args.data.prop("items").length().to_number()]),
            )
            .with("on", "on")
            .with("off", "off")
            .with("flag", args.data.prop("name"))
            .with("not", true)
            .with(
                "text",
                format!("true null {} 0 1.5 1,2,3", None::<Value>.to_text()),
            )
            .with("sum", add(1.0 + 2.0, args.data.prop("name")))
            .with("minus", "5".to_number() - 2.0)
            .with("plus", "52")
            .with("divided", 1.0 / 3.0)
            .with("rest", -7.0 % 3.0)
            .with("power", f64::powf(2.0, 10.0))
            .with("bits", f64::from(to_int32(f64::from(to_int32(5) & 3)) | 8))
            .with("shifted", f64::from((to_int32(-1) as u32).wrapping_shr(28))),
    )
}

pub fn known_before_change_6(args: BeforeChangeArgs) -> Option<Document> {
    let mut text: Option<Value> = Some(Value::from(""));
    for letter in "Tr🚚 ".each().iter() {
        text = Some(add(letter, &text));
    }
    for item in levels().each().iter() {
        text = Some(add(
            &text,
            format!(
                "{}{}",
                item.prop("name").to_text(),
                item.prop("from").to_text()
            ),
        ));
    }
    for item_2 in pairs().each().iter() {
        text = Some(add(&text, item_2.prop(0).repeated(item_2.prop(1))));
    }
    for key in keys(prices()).list().into_iter().flatten() {
        text = Some(add(&text, key.length()));
    }
    for i in 0..3 {
        text = Some(add(&text, add(json!(["b", "a", "x"]).prop(i).cloned(), i)));
    }
    for i_2 in (0..=f64::max(5.0 - 1.0, -1.0) as i64).rev().step_by(4) {
        text = Some(add(&text, "Tr🚚 ".to_json().prop(i_2).cloned()));
    }
    let own = join_lists([
        Some(json!(["b", "a", "x"])),
        args.data.prop("items").list().map(|items| {
            items
                .iter()
                .map(|item_3| item_3.prop("name").cloned())
                .collect::<Value>()
        }),
    ]);
    Some(
        Document::new()
            .with("text", &text)
            .with("own", &own)
            .with("unique", Set::new(&own).values().length())
            .with("isLong", text.length().to_number() > (5.0 * 2.0)),
    )
}

pub fn known_before_change_7(args: BeforeChangeArgs) -> Option<Document> {
    let kind = if args.data.prop("items").length().to_number() > 2.0 {
        "many".to_string()
    } else {
        (if args.data.prop("items").length().is(1) {
            "one"
        } else {
            "some"
        })
        .to_string()
    };
    if kind == "many" {
        Some(
            Document::new()
                .with("kind", &kind)
                .with("size", kind.length()),
        )
    } else if kind == "b" {
        Some(document! { "kind": "never" })
    } else {
        Some(
            Document::new()
                .with("kind", &kind)
                .with("length", kind.length())
                .with("first", kind.at(0))
                .with(
                    "last",
                    kind.to_json()
                        .prop(kind.length().to_number() - 1.0)
                        .cloned(),
                ),
        )
    }
}
