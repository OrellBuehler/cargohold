use cargohold::{
    BeforeChangeArgs, Document, Value, document,
    js::{
        Append, Assign, Js, Map, Prop, add, join_lists, kept_numbers, keys, largest, parse_float,
        parse_int, run, smallest,
    },
    json,
};

fn parse_time(text: Option<&Value>) -> Option<Value> {
    let source = text.split(":").list().map(|items| {
        items
            .iter()
            .map(|item| item.to_number().to_json())
            .collect::<Value>()
    });
    Some(Value::from(
        Document::new()
            .with("hour", source.prop(0))
            .with("minute", source.prop(1)),
    ))
}

pub fn minutes_of(time: Option<&Value>) -> Option<Value> {
    let source = time.split(":").list().map(|items| {
        items
            .iter()
            .map(|item| item.to_number().to_json())
            .collect::<Value>()
    });
    if source.prop(0).kept_number().to_number().is_nan()
        || source.prop(1).kept_number().to_number().is_nan()
    {
        return Some(Value::Null);
    }
    Some(add(
        source.prop(0).kept_number().to_number() * 60.0,
        source.prop(1).kept_number(),
    ))
}

pub fn numbers_before_change_2(_: BeforeChangeArgs) -> Option<Document> {
    let mut found: Option<Value> = Some(json!([]));
    for time in json!(["12:30", "ab:cd", "7", "7:", "25:10"]).each().iter() {
        let source = time.split(":").list().map(|items| {
            items
                .iter()
                .map(|part| parse_int(part, 10).to_json())
                .collect::<Value>()
        });
        found.append(
            Document::new()
                .with(
                    "sum",
                    add(source.prop(0).kept_number(), source.prop(1).kept_number()),
                )
                .with("isWhole", source.prop(0).kept_number().is_whole())
                .with(
                    "isHour",
                    source.prop(0).kept_number().to_number() >= 0.0
                        && source.prop(0).kept_number().to_number() < 24.0,
                )
                .with("isShort", source.prop(1).is_undefined())
                .with(
                    "text",
                    format!("{}h", source.prop(0).kept_number().to_text()),
                )
                .with("kind", source.prop(0).kept_number().type_of())
                .with(
                    "filled",
                    json!([
                        source.prop(0).kept_number().defined_or(5),
                        source.prop(1).kept_number().defined_or(5),
                        source.prop(0).kept_number().truthy_or(6)
                    ]),
                ),
        );
    }
    Some(Document::new().with("found", &found))
}

pub fn numbers_before_change_3(_: BeforeChangeArgs) -> Option<Document> {
    let mut found: Option<Value> = Some(json!([]));
    for time in json!(["12:30", "ab:cd", "7", "7:", "25:10"]).each().iter() {
        let source = time.split(":").list().map(|items| {
            items
                .iter()
                .map(|item| item.to_number().to_json())
                .collect::<Value>()
        });
        let hour = source.prop(0).given_or(0);
        let minute = source.prop(1).given_or(0);
        found.append(
            Document::new()
                .with("hour", &hour)
                .with("minute", &minute)
                .with("sum", add(hour.kept_number(), minute.kept_number()))
                .with(
                    "isHour",
                    hour.kept_number().to_number() >= 0.0 && hour.kept_number().to_number() <= 23.0,
                ),
        );
    }
    let source_2 = parse_time(Some(&Value::from("ab:10")));
    Some(
        Document::new()
            .with("found", &found)
            .with("isBad", source_2.prop("hour").kept_number().is_nan())
            .with("next", add(source_2.prop("minute").kept_number(), 1))
            .with(
                "isLate",
                !source_2
                    .prop("hour")
                    .kept_number()
                    .to_number()
                    .is_at_least(0.0),
            ),
    )
}

pub fn numbers_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    let words = args.data.prop("name").split(" ");
    Some(
        Document::new()
            .with(
                "finite",
                words
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|word| parse_float(word).to_json())
                            .collect::<Value>()
                    })
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .filter(|item| item.kept_number().is_number())
                            .cloned()
                            .collect::<Value>()
                    }),
            )
            .with(
                "known",
                args.data
                    .prop("tags")
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|item| item.to_number().to_json())
                            .collect::<Value>()
                    })
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .filter(|tag| !tag.kept_number().to_number().is_nan())
                            .cloned()
                            .collect::<Value>()
                    }),
            )
            .with(
                "isAnyBad",
                args.data
                    .prop("tags")
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|item| item.to_number().to_json())
                            .collect::<Value>()
                    })
                    .list()
                    .is_some_and(|items| {
                        items
                            .iter()
                            .any(|item| item.kept_number().to_number().is_nan())
                    }),
            )
            .with(
                "areWhole",
                args.data
                    .prop("tags")
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|item| item.to_number().to_json())
                            .collect::<Value>()
                    })
                    .list()
                    .is_some_and(|items| items.iter().all(|item| item.kept_number().is_whole())),
            )
            .with(
                "set",
                args.data
                    .prop("tags")
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|tag| tag.trimmed().to_number().to_json())
                            .collect::<Value>()
                    })
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .filter(|item| item.is_truthy())
                            .cloned()
                            .collect::<Value>()
                    }),
            )
            .with(
                "same",
                args.data
                    .prop("tags")
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|item| item.to_number().to_json())
                            .collect::<Value>()
                    })
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .filter(|tag| tag.kept_number().is(tag.kept_number()))
                            .cloned()
                            .collect::<Value>()
                    })
                    .length(),
            ),
    )
}

pub fn numbers_before_change_5(args: BeforeChangeArgs) -> Option<Document> {
    let prices = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                (item.prop("price").to_number() * item.prop("quantity").to_number()).to_json()
            })
            .collect::<Value>()
    });
    let mut total: Option<Value> = Some(json!(0));
    for price in prices.each().iter() {
        if price.kept_number().is_nan() {
            continue;
        }
        total = Some(add(total.kept_number(), price.kept_number()));
    }
    Some(
        Document::new()
            .with("total", &total)
            .with(
                "all",
                run(|| {
                    let mut all: Option<Value> = Some(json!(0));
                    for value in prices.list().into_iter().flatten() {
                        all = run(|| Some(add(all.kept_number(), value.kept_number())));
                    }
                    all
                }),
            )
            .with("most", largest(kept_numbers(&prices)))
            .with(
                "big",
                prices.list().map(|items| {
                    items
                        .iter()
                        .filter(|own| own.kept_number().to_number() > 2.0)
                        .cloned()
                        .collect::<Value>()
                }),
            ),
    )
}

pub fn numbers_before_change_6(args: BeforeChangeArgs) -> Option<Document> {
    let mut state = document! { "sum": 0, "count": 0 };
    let mut total: Option<Value> = Some(json!(0));
    for item in args.data.prop("items").each().iter() {
        let value = add(
            state.prop("sum").kept_number(),
            item.prop("quantity").to_number(),
        );
        state.assign("sum", value);
        let value = add(state.prop("count"), 1);
        state.assign("count", value);
        total = Some(add(
            total.kept_number(),
            item.prop("price").to_number() * item.prop("quantity").to_number(),
        ));
    }
    let is_bad = json!([
        state.prop("sum").kept_number().to_number().is_nan(),
        total.kept_number().to_number().is_nan()
    ]);
    Some(
        state
            .clone()
            .with(
                "average",
                state.prop("sum").kept_number().to_number() / state.prop("count").to_number(),
            )
            .with("total", &total)
            .with("isBad", &is_bad),
    )
}

pub fn numbers_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("name").to_number();
    args.data.assign("vat", value);
    let mut size: Option<Value> = args.data.prop("name").cloned();
    size = size.to_number().to_json();
    if size.kept_number().to_number().is_nan() {
        size = Some(json!(-1));
    }
    let own = Document::new()
        .with("size", args.data.prop("name").to_number())
        .with("other", parse_float(args.data.prop("start")));
    Some(
        Document::new()
            .with("isBad", args.data.prop("vat").kept_number().is_nan())
            .with("size", &size)
            .with("own", &own)
            .with(
                "sizes",
                json!([
                    own.prop("size").kept_number().truthy_or(5),
                    own.prop("size").kept_number().defined_or(5),
                    own.prop("size").kept_number().to_number().is_nan(),
                    own.prop("other").kept_number().to_number().is_nan()
                ]),
            ),
    )
}

pub fn numbers_before_change_8(args: BeforeChangeArgs) -> Option<Document> {
    let mut counts = Map::default();
    let mut by_name = Document::new();
    for item in args.data.prop("items").each().iter() {
        counts.set(item.prop("id"), parse_int(item.prop("name"), 0));
        by_name.assign(
            &item.prop("name").to_text(),
            item.prop("names").prop(0).to_number(),
        );
    }
    let first = counts.get(1).cloned();
    Some(
        Document::new()
            .with("isBad", first.kept_number().is_nan())
            .with("first", first.kept_number().defined_or("none"))
            .with(
                "bad",
                keys(&by_name).list().map(|items| {
                    items
                        .iter()
                        .filter(|name| {
                            by_name
                                .prop(&name.to_text())
                                .kept_number()
                                .to_number()
                                .is_nan()
                        })
                        .cloned()
                        .collect::<Value>()
                }),
            ),
    )
}

pub fn numbers_before_change_9(args: BeforeChangeArgs) -> Option<Document> {
    let mut lowest: Option<Value> = None;
    let mut highest: Option<Value> = None;
    let mut least: Option<Value> = None;
    let mut name: Option<Value> = Some(Value::Null);
    for item in args.data.prop("items").each().iter() {
        if item
            .prop("price")
            .is_below(lowest.missing_as(f64::INFINITY))
        {
            lowest = item.prop("price").cloned();
        }
        if item
            .prop("price")
            .is_above(highest.missing_as(-f64::INFINITY))
        {
            highest = item.prop("price").cloned();
            name = item.prop("name").cloned();
        }
        least = smallest([
            least.kept_number().unwrap_or(f64::INFINITY),
            item.prop("price").to_number(),
        ])
        .to_json();
    }
    Some(
        Document::new()
            .with(
                "lowest",
                if lowest.missing_as(f64::INFINITY).is(f64::INFINITY) {
                    Some(Value::Null)
                } else {
                    lowest.missing_as(f64::INFINITY).to_json()
                },
            )
            .with(
                "highest",
                if highest.missing_as(-f64::INFINITY).is_number() {
                    highest.missing_as(-f64::INFINITY).to_json()
                } else {
                    Some(json!(0))
                },
            )
            .with("least", least.kept_number().unwrap_or(f64::INFINITY))
            .with("name", &name)
            .with(
                "range",
                highest.missing_as(-f64::INFINITY).to_number()
                    - lowest.missing_as(f64::INFINITY).to_number(),
            ),
    )
}

pub fn numbers_before_change_10(args: BeforeChangeArgs) -> Option<Document> {
    let least_2 = run(|| {
        let mut least: Option<Value> = None;
        for item in args.data.prop("items").list().into_iter().flatten() {
            least = run(|| {
                smallest([
                    least.kept_number().unwrap_or(f64::INFINITY),
                    item.prop("price").to_number(),
                ])
                .to_json()
            });
        }
        least
    })
    .kept_number()
    .unwrap_or(f64::INFINITY);
    let mut by_name = Document::new();
    for item_2 in args.data.prop("items").each().iter() {
        by_name.assign(
            &item_2.prop("name").to_text(),
            largest([
                (if !item_2.prop("price").is_nullish() {
                    item_2.prop("price").to_number()
                } else {
                    -f64::INFINITY
                }),
                1.0,
            ]),
        );
    }
    let order = join_lists([args.data.prop("items").cloned()]).sorted(|a, b| {
        (if !a.prop("quantity").is_nullish() {
            a.prop("quantity").to_number()
        } else {
            f64::INFINITY
        }) - (if !b.prop("quantity").is_nullish() {
            b.prop("quantity").to_number()
        } else {
            f64::INFINITY
        })
    });
    Some(
        Document::new()
            .with("least", least_2)
            .with("byName", &by_name)
            .with(
                "order",
                order.list().map(|items| {
                    items
                        .iter()
                        .map(|item_3| item_3.prop("name").cloned())
                        .collect::<Value>()
                }),
            ),
    )
}
