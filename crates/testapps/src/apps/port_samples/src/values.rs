use cargohold::{
    BeforeChangeArgs, Document, Result, Value,
    js::{
        Append, Assign, Js, Prop, Set, Take, add, empty_list, encode_uri_component, entries,
        from_entries, join_lists, keys, largest, numbers, parse_float, parse_int, parse_json,
        pattern, run, smallest, stringify, to_fixed, to_int32, without,
    },
    json,
};

pub fn values_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("name")
        .lower_case()
        .replaced(pattern!("[^a-z0-9]+", "g"), "-")
        .replaced(pattern!("(^-|-$)", "g"), "");
    args.data.assign("slug", value);
    let value = args
        .data
        .prop("name")
        .split(" ")
        .list()
        .map(|items| {
            items
                .iter()
                .map(|part| part.prop(0).cloned())
                .collect::<Value>()
        })
        .join("")
        .upper_case();
    args.data.assign("initials", value);
    Some(args.data)
}

pub fn values_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = to_fixed(
        run(|| {
            let mut sum: Option<Value> = Some(json!(0));
            for item in args.data.prop("items").list().into_iter().flatten() {
                sum = run(|| {
                    Some(add(
                        &sum,
                        item.prop("price").to_number()
                            * item.prop("quantity").defined_or(1).to_number(),
                    ))
                });
            }
            sum
        })
        .to_number(),
        2,
    );
    args.data.assign("total", value);
    let value =
        ((args.data.prop("items").prop(0).prop("price").to_number() * 100.0) + 0.5).floor() / 100.0;
    args.data.assign("rounded", value);
    let value = largest(numbers(args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item_2| item_2.prop("price").cloned())
            .collect::<Value>()
    })));
    args.data.assign("max", value);
    let value = smallest(
        [0.0]
            .into_iter()
            .chain(numbers(args.data.prop("items").list().map(|items| {
                items
                    .iter()
                    .map(|item_2| item_2.prop("price").cloned())
                    .collect::<Value>()
            }))),
    );
    args.data.assign("min", value);
    Some(args.data)
}

pub fn values_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with("name", args.data.prop("name"))
            .with("first", args.data.prop("items").prop(0))
            .with("vat", args.data.prop("vat").defined_or(0.5)),
    )
}

pub fn values_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                json!({ "b": "Bee", "a": "Ay" })
                    .prop(&item.prop("name").to_text())
                    .cloned()
                    .defined_or("none")
            })
            .collect::<Value>()
    });
    args.data.assign("labels", value);
    let value = json!({ "b": "Bee", "a": "Ay" })
        .prop(&args.data.prop("items").prop(0).prop("name").to_text())
        .cloned()
        .truthy_or(args.data.prop("name"));
    args.data.assign("label", value);
    Some(args.data)
}

pub fn values_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    if args.data.prop("items").length().is(1) {
        args.data.assign("kind", "single");
    } else if args.data.prop("items").length().is(2) || args.data.prop("items").length().is(3) {
        args.data.assign("kind", "few");
    } else {
        args.data.assign("kind", "many");
    }
    Some(args.data)
}

pub fn values_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("name")
        .split(pattern!(r"\s+"))
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|word| word.length().to_number() > 0.0)
                .cloned()
                .collect::<Value>()
        })
        .length();
    args.data.assign("words", value);
    let value = if args.data.prop("name").length().to_number() > 3.0 {
        Some(Value::from(format!(
            "{}...",
            args.data.prop("name").substring(0, 3).to_text()
        )))
    } else {
        args.data.prop("name").cloned()
    };
    args.data.assign("short", value);
    let value = args.data.prop("name").starts_with("O");
    args.data.assign("starts", value);
    let value = args.data.prop("name").index_of("e");
    args.data.assign("at", value);
    Some(args.data)
}

pub fn values_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = join_lists([args.data.prop("items").cloned()])
        .sorted(|a, b| a.prop("price").to_number() - b.prop("price").to_number())
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item| item.prop("id").cloned())
                .collect::<Value>()
        });
    args.data.assign("sorted", value);
    let value = join_lists([args.data.prop("items").cloned()])
        .sorted(|a, b| {
            if a.prop("name").is_above(b.prop("name")) {
                1.0
            } else {
                -1.0
            }
        })
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item| item.prop("name").cloned())
                .collect::<Value>()
        });
    args.data.assign("byName", value);
    Some(args.data)
}

pub fn values_before_change_8(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| item.prop("id").cloned())
            .collect::<Value>()
    });
    args.data.assign("ids", value);
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(
                    Document::new()
                        .with("id", item.prop("id"))
                        .with("title", item.prop("name"))
                        .with("rest", without(item, &["id", "name"])),
                ))
            })
            .collect::<Value>()
    });
    args.data.assign("objects", value);
    Some(args.data)
}

pub fn values_before_change_9(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("vat").type_of() == "number";
    args.data.assign("isNumber", value);
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| Some(Value::from(item.prop("id").type_of() == "string")))
            .collect::<Value>()
    });
    args.data.assign("isText", value);
    let value = args.data.prop("items").list().is_some_and(|items| {
        items
            .iter()
            .all(|item| item.type_of() == "object" && !item.is_null())
    });
    args.data.assign("isObject", value);
    let value = args.data.prop("tags").is_array();
    args.data.assign("isArray", value);
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| Some(Value::from(item.prop("names").type_of())))
            .collect::<Value>()
    });
    args.data.assign("kinds", value);
    Some(args.data)
}

pub fn values_before_change_10(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut text: Option<Value> = Some(Value::from(""));
    for i in 0..args.data.prop("items").length().to_number().ceil() as i64 {
        text = Some(add(
            &text,
            format!(
                "{}:{};",
                i,
                args.data.prop("items").prop(i).prop("name").to_text()
            ),
        ));
    }
    args.data.assign("text", &text);
    Some(args.data)
}

pub fn values_before_change_11(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut n: Option<Value> = Some(json!(0));
    while n.to_number() < 5.0 {
        n = Some(add(&n, 2));
        if n.is(4) {
            break;
        }
    }
    args.data.assign("n", &n);
    Some(args.data)
}

pub fn values_before_change_12(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = (args.data.prop("items").prop(0).prop("price").to_number() + parse_int("12px", 10))
        + parse_float("1.5");
    args.data.assign("sum", value);
    let value = args.data.prop("name").to_number().is_nan();
    args.data.assign("isNaN", value);
    let value = args.data.prop("items").prop(0).prop("price").is_whole();
    args.data.assign("isInteger", value);
    args.data
        .assign("fixed", to_fixed(1.005 * 100.0, 1).to_number());
    Some(args.data)
}

pub fn values_before_change_13(mut args: BeforeChangeArgs) -> Option<Document> {
    if !args.data.prop("lines").is_truthy() {
        args.data.assign("lines", json!([]));
    }
    args.data.append_at(&["lines"], json!({ "a": 3 }));
    let value = args.data.prop("lines").length();
    args.data.assign("count", value);
    Some(args.data)
}

pub fn values_before_change_14(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = Some(Value::from(
        Document::new()
            .with_all(args.data.prop("meta"))
            .with("title", args.data.prop("name"))
            .with("tags", args.data.prop("tags").join(", ")),
    ));
    args.data.assign("meta", value);
    let value = args.data.prop("meta").prop("title").truthy_or("none");
    args.data.assign_at(&["meta", "title"], value);
    Some(args.data)
}

pub fn values_before_change_15(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                if item.prop("id").is(1) {
                    Some(Value::from(Document::new().with_all(item).with("price", 0)))
                } else {
                    item.to_json()
                }
            })
            .collect::<Value>()
    });
    args.data.assign("items", value);
    let value = args
        .data
        .prop("items")
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|item| !item.prop("id").is(1))
                .cloned()
                .collect::<Value>()
        })
        .length();
    args.data.assign("rest", value);
    Some(args.data)
}

pub fn values_before_change_16(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("items")
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_truthy())
                .cloned()
                .collect::<Value>()
        })
        .slice(0, 2);
    args.data.assign("items", value);
    let value = if args.data.prop("tags").includes("a") {
        args.data.prop("tags").cloned()
    } else {
        Some(join_lists([
            args.data.prop("tags").cloned(),
            Some(json!(["a"])),
        ]))
    };
    args.data.assign("tags", value);
    Some(args.data)
}

pub fn values_before_change_17(mut args: BeforeChangeArgs) -> Option<Document> {
    let found = args
        .data
        .prop("items")
        .list()
        .and_then(|items| items.iter().find(|item| item.prop("name").is("a")))
        .cloned();
    args.data.assign("found", &found);
    args.data
        .assign("price", found.prop("price").defined_or(Value::Null));
    args.data.assign(
        "quantity",
        if found.is_truthy() {
            found.prop("quantity").cloned()
        } else {
            Some(json!(0))
        },
    );
    Some(args.data)
}

pub fn values_before_change_18(mut args: BeforeChangeArgs) -> Option<Document> {
    let groups = run(|| {
        let mut all: Option<Value> = Some(json!({}));
        for item in args.data.prop("items").list().into_iter().flatten() {
            all = run(|| {
                if !all.prop(&item.prop("name").to_text()).is_truthy() {
                    all.assign(&item.prop("name").to_text(), json!([]));
                }
                all.append_at(&[&item.prop("name").to_text()], item);
                all
            });
        }
        all
    });
    args.data.assign("groups", &groups);
    args.data.assign("names", keys(&groups).sorted_as_texts());
    Some(args.data)
}

pub fn values_before_change_19(args: BeforeChangeArgs) -> Option<Document> {
    let map = run(|| {
        let mut all: Option<Value> = Some(json!({}));
        for item in args.data.prop("items").list().into_iter().flatten() {
            all = run(|| {
                Some(Value::from(
                    Document::new()
                        .with_all(&all)
                        .with(&item.prop("id").to_text(), item.prop("name")),
                ))
            });
        }
        all
    });
    map.object()
}

pub fn values_before_change_20(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = stringify(
        Document::new()
            .with("name", args.data.prop("name"))
            .with("vat", args.data.prop("vat")),
    );
    args.data.assign("text", value);
    let value = parse_json(args.data.prop("text"))?.prop("name").cloned();
    args.data.assign("parsed", value);
    let value = stringify(args.data.prop("items").prop(0)).length();
    args.data.assign("pretty", value);
    Ok(Some(args.data))
}

pub fn values_before_change_21(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("vat").truthy_or("none");
    args.data.assign("x", value);
    let value = args.data.prop("vat").defined_or("none");
    args.data.assign("y", value);
    let value = !args.data.prop("vat").is_truthy();
    args.data.assign("z", value);
    let value =
        args.data.prop("name").is_truthy() && args.data.prop("items").length().to_number() > 0.0;
    args.data.assign("w", value);
    Some(args.data)
}

pub fn values_before_change_22(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("vat").to_text();
    args.data.assign("a", value);
    let value = args.data.prop("missing").to_text();
    args.data.assign("b", value);
    let value = args.data.prop("items").prop(0).prop("price").to_text();
    args.data.assign("c", value);
    let value = format!(
        "{}-{}",
        args.data.prop("items").prop(0).prop("id").to_text(),
        args.data.prop("name").to_text()
    );
    args.data.assign("d", value);
    let value = add(
        args.data.prop("items").prop(0).prop("price"),
        args.data.prop("items").prop(0).prop("quantity"),
    );
    args.data.assign("e", value);
    Some(args.data)
}

pub fn values_before_change_23(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("name")
        .trimmed()
        .replaced(pattern!(" ", "g"), "_")
        .replaced("x", "y");
    args.data.assign("name", value);
    let value = args
        .data
        .prop("items")
        .prop(0)
        .prop("id")
        .to_text()
        .pad_start(5, "0")
        .pad_end(7, "-");
    args.data.assign("padded", value);
    args.data.assign("repeated", "ab".repeated(2));
    let value = add(
        args.data.prop("name").char_at(0).upper_case(),
        args.data.prop("name").slice(1, None::<Value>),
    );
    args.data.assign("char", value);
    Some(args.data)
}

pub fn values_before_change_24(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign("none", Value::Null);
    let value = args.data.prop("none").is_null();
    args.data.assign("isNull", value);
    let value = args.data.prop("missing").is_undefined();
    args.data.assign("isUndefined", value);
    let value = args.data.prop("missing").is_nullish();
    args.data.assign("isNullish", value);
    args.data.shift_remove("none");
    Some(args.data)
}

pub fn values_before_change_25(mut args: BeforeChangeArgs) -> Option<Document> {
    let keys = keys(&args.data);
    for key in keys.list().into_iter().flatten() {
        if args.data.prop(&key.to_text()).type_of() == "string" {
            let value = args.data.prop(&key.to_text()).trimmed();
            args.data.assign(&key.to_text(), value);
        }
    }
    Some(args.data)
}

pub fn values_before_change_26(mut args: BeforeChangeArgs) -> Option<Document> {
    for item in entries(&args.data).list().into_iter().flatten() {
        if item.prop(1).is("") || item.prop(1).is_null() {
            args.data.shift_remove(&item.prop(0).to_text());
        }
    }
    Some(args.data)
}

pub fn values_before_change_27(args: BeforeChangeArgs) -> Option<Document> {
    let clean = from_entries(entries(&args.data).list().map(|items| {
        items
            .iter()
            .filter(|item| item.prop(1).type_of() != "object")
            .cloned()
            .collect::<Value>()
    }));
    Some(clean)
}

pub fn values_before_change_28(args: BeforeChangeArgs) -> Option<Document> {
    let upper = from_entries(
        entries(args.data.prop("items").prop(0))
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|item| {
                        Some(json!([
                            item.prop(0).upper_case().to_json(),
                            item.prop(1).cloned()
                        ]))
                    })
                    .collect::<Value>()
            }),
    );
    Some(upper)
}

pub fn values_before_change_29(mut args: BeforeChangeArgs) -> Option<Document> {
    for key in keys(args.data.prop("items").prop(0))
        .list()
        .into_iter()
        .flatten()
    {
        let value = args
            .data
            .prop("items")
            .prop(0)
            .prop(&key.to_text())
            .cloned();
        args.data.assign(&format!("item_{}", key.to_text()), value);
    }
    Some(args.data)
}

pub fn values_before_change_30(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(
                    Document::new().with("name", item.prop("name")).with(
                        "names",
                        item.prop("names").truthy_or(json!([])).list().map(|items| {
                            items
                                .iter()
                                .map(|name| name.upper_case().to_json())
                                .collect::<Value>()
                        }),
                    ),
                ))
            })
            .collect::<Value>()
    });
    args.data.assign("walked", value);
    Some(args.data)
}

pub fn values_before_change_31(mut args: BeforeChangeArgs) -> Option<Document> {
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

pub fn values_before_change_32(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = Set::new(args.data.prop("tags").list().map(|items| {
        items
            .iter()
            .map(|tag| tag.trimmed().to_json())
            .collect::<Value>()
    }))
    .values();
    args.data.assign("tags", value);
    let value = Set::new(args.data.prop("tags")).len();
    args.data.assign("set", value);
    Some(args.data)
}

pub fn values_before_change_33(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "range",
        empty_list(3).list().map(|items| {
            items
                .iter()
                .zip(0i64..)
                .map(|(_, index)| ((index as f64) * 2.0).to_json())
                .collect::<Value>()
        }),
    );
    args.data.assign("filled", empty_list(2).filled(0));
    args.data.assign("keys", empty_list(3).indexes());
    Some(args.data)
}

pub fn values_before_change_34(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = if args.data.prop("items").prop(0).prop("price").to_number() > 2.0
        && args.data.prop("items").prop(0).prop("price").to_number() <= 10.0
    {
        "mid".to_string()
    } else {
        (if args.data.prop("items").prop(0).prop("price").to_number() > 10.0 {
            "high"
        } else {
            "low"
        })
        .to_string()
    };
    args.data.assign("price", value);
    Some(args.data)
}

pub fn values_before_change_35(mut args: BeforeChangeArgs) -> Option<Document> {
    let source = args.data.prop("name").split(" ");
    args.data.assign("first", source.prop(0));
    args.data.assign("last", source.prop(1).defined_or("none"));
    Some(args.data)
}

pub fn values_before_change_36(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("start")
        .found(pattern!(r"^(\d{4})-(\d{2})"))
        .prop(1)
        .cloned();
    args.data.assign("match", value);
    let value = pattern!(r"^\d+$").test(args.data.prop("name"));
    args.data.assign("test", value);
    let result = args.data.prop("start").found(pattern!(r"(\d+)-(\d+)"));
    args.data.assign(
        "month",
        if result.is_truthy() {
            result.prop(2).cloned()
        } else {
            Some(Value::Null)
        },
    );
    Some(args.data)
}

pub fn values_before_change_37(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("name")
        .replaced_with(pattern!("[aeiou]", "gi"), |found| {
            found.group(0).upper_case().to_text()
        });
    args.data.assign("replaced", value);
    args.data.assign(
        "camel",
        "some-text-here".replaced_with(pattern!("-([a-z])", "g"), |found| {
            found.group(1).upper_case().to_text()
        }),
    );
    Some(args.data)
}

pub fn values_before_change_38(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign("nested", json!({ "a": { "b": 0 } }));
    args.data.assign_at(&["nested", "a", "b"], 7);
    args.data.assign_at(&["nested", "a", "c"], json!([1, 2]));
    args.data.append_at(&["nested", "a", "c"], 3);
    Some(args.data)
}

pub fn values_before_change_39(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.append_at(&["items"], json!({ "id": 9 }));
    let value = args.data.prop("items").length();
    args.data.assign("count", value);
    Some(args.data)
}

pub fn values_before_change_40(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign_at(&["items", "0", "price"], 42);
    args.data.assign_at(&["items", "0", "changed"], true);
    Some(args.data)
}

pub fn values_before_change_41(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign_at(&["items", "0", "price"], 5);
    args.data.assign_at(
        &[
            "items",
            &(args.data.prop("items").length().to_number() - 1.0).to_text(),
            "last",
        ],
        true,
    );
    Some(args.data)
}

pub fn values_before_change_42(mut args: BeforeChangeArgs) -> Option<Document> {
    let last = args.data.take_last_at(&["items"]);
    args.data.assign("last", &last);
    let first = args.data.take_first_at(&["items"]);
    args.data.assign("first", &first);
    Some(args.data)
}

pub fn values_before_change_43(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.splice_at(&["items"], 0, 1, Value::Null);
    args.data.splice_at(&["items"], 1, 0, json!([{ "id": 7 }]));
    Some(args.data)
}

pub fn values_before_change_44(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("items")
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item| item.prop("name").cloned())
                .collect::<Value>()
        })
        .concat(json!(["z"]))
        .join("/");
    args.data.assign("joined", value);
    let value = args
        .data
        .prop("items")
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item| item.prop("name").cloned())
                .collect::<Value>()
        })
        .last_index_of("b");
    args.data.assign("index", value);
    Some(args.data)
}

pub fn values_before_change_45(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign("total", 0);
    for item in args.data.prop("items").list().cloned().unwrap_or_default() {
        if !item.prop("quantity").is_truthy() {
            continue;
        }
        let value = add(
            args.data.prop("total"),
            item.prop("price").to_number() * item.prop("quantity").to_number(),
        );
        args.data.assign("total", value);
    }
    Some(args.data)
}

pub fn values_before_change_46(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = if args.data.prop("items").length().is_truthy() {
        args.data.prop("items").prop(0).prop("name").cloned()
    } else {
        None
    };
    args.data.assign("a", value);
    let value = json!([1, 2, 3]).includes(args.data.prop("items").prop(0).prop("id"));
    args.data.assign("b", value);
    let value = ["b", "x"]
        .iter()
        .any(|item| args.data.prop("items").prop(0).prop("name").is(item));
    args.data.assign("c", value);
    let value = args.data.prop("items").prop(0).has("price");
    args.data.assign("d", value);
    let value = args.data.prop("items").prop(0).has("zzz");
    args.data.assign("e", value);
    let value = args.data.prop("items").prop(0).has("id");
    args.data.assign("f", value);
    Some(args.data)
}

pub fn values_before_change_47(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "pow",
        (((f64::powf(2.0, 3.0) + (7.0 % 3.0)) - f64::abs(-2.0)) + f64::trunc(2.7))
            + f64::sqrt(16.0),
    );
    args.data.assign(
        "bits",
        f64::from(to_int32(f64::from(to_int32(5) & to_int32(3))) | to_int32(8)),
    );
    let value = -args.data.prop("items").prop(0).prop("price").to_number();
    args.data.assign("neg", value);
    args.data.assign("plus", "12".to_number());
    Some(args.data)
}

pub fn values_before_change_48(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut status: Option<Value> = Some(Value::from("draft"));
    if args.data.prop("name").is_truthy() {
        status = Some(Value::from("named"));
    } else if args.data.prop("tags").length().is_truthy() {
        status = Some(Value::from("tagged"));
    }
    args.data.assign("status", &status);
    Some(args.data)
}

pub fn values_before_change_49(mut args: BeforeChangeArgs) -> Option<Document> {
    'outer: for item in args.data.prop("items").list().cloned().unwrap_or_default() {
        for name in item
            .prop("names")
            .truthy_or(json!([]))
            .list()
            .into_iter()
            .flatten()
        {
            if name.is("zz") {
                continue 'outer;
            }
            args.data.assign("hit", name);
        }
    }
    Some(args.data)
}

pub fn values_before_change_50(mut args: BeforeChangeArgs) -> Option<Document> {
    loop {
        let value = add(args.data.prop("vat").truthy_or(0), 1);
        args.data.assign("vat", value);
        if !args.data.prop("vat").to_number().is_below(3.0) {
            break;
        }
    }
    Some(args.data)
}

pub fn values_before_change_51(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("name")
        .replaced(pattern!("&", "g"), "&amp;")
        .replaced(pattern!("<", "g"), "&lt;");
    args.data.assign("escaped", value);
    let value = format!(
        "/{}",
        json!([
            args.data.prop("name").cloned(),
            args.data.prop("items").prop(0).prop("name").cloned()
        ])
        .list()
        .map(|items| items
            .iter()
            .map(|item| Some(Value::from(encode_uri_component(item))))
            .collect::<Value>())
        .join("/")
        .to_text()
    );
    args.data.assign("url", value);
    let value = args.data.prop("name").lower_case();
    args.data.assign("lower", value);
    let value = args
        .data
        .prop("items")
        .prop(0)
        .prop("name")
        .normalized("NFD")
        .replaced(pattern!(r"[\u0300-\u036f]", "g"), "");
    args.data.assign("normalized", value);
    Some(args.data)
}

pub fn values_before_change_52(args: BeforeChangeArgs) -> Option<Document> {
    let rest = without(&args.data, &["items"]);
    let source = Document::new().with("a", 1).with("b", rest.prop("name"));
    Some(
        Document::new()
            .with("a", source.prop("a"))
            .with("b", source.prop("b"))
            .with("keys", keys(&rest).length()),
    )
}

pub fn values_before_change_53(mut args: BeforeChangeArgs) -> Option<Document> {
    if run(|| -> Result<_> {
        let value = parse_json(args.data.prop("name"))?;
        args.data.assign("json", value);
        Ok(())
    })
    .is_err()
    {
        args.data.assign("json", Value::Null);
    }
    args.data.assign("done", true);
    Some(args.data)
}

pub fn values_before_change_54(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("items")
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    item.prop("price").is_truthy() && item.prop("price").to_number() > 0.0
                })
                .cloned()
                .collect::<Value>()
        })
        .length();
    args.data.assign("valid", value);
    let value = args
        .data
        .prop("items")
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|item| {
                    !(item.prop("price").is_truthy() && item.prop("price").to_number() > 0.0)
                })
                .cloned()
                .collect::<Value>()
        })
        .length();
    args.data.assign("invalid", value);
    Some(args.data)
}

pub fn values_before_change_55(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = {
        let mut items = Vec::new();
        for item in args.data.prop("items").list().into_iter().flatten() {
            let total =
                item.prop("price").to_number() * item.prop("quantity").truthy_or(0).to_number();
            if total > 5.0 {
                items.push(Value::from(
                    Document::new()
                        .with_all(item)
                        .with("total", total)
                        .with("big", true),
                ));
                continue;
            }
            items.push(Value::from(
                Document::new().with_all(item).with("total", total),
            ));
        }
        Value::Array(items)
    };
    args.data.assign("items", value);
    Some(args.data)
}

pub fn values_before_change_56(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("items")
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item| {
                    Some(json!([
                        item.prop("id").cloned(),
                        item.prop("name").cloned()
                    ]))
                })
                .collect::<Value>()
        })
        .flat();
    args.data.assign("list", value);
    let value = join_lists([args.data.prop("name").cloned()]).length();
    args.data.assign("chars", value);
    let value = args.data.prop("name").split("").reversed().join("");
    args.data.assign("upper", value);
    Some(args.data)
}

pub fn values_before_change_57(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = if args.data.prop("items").length().to_number() > 0.0 {
        (run(|| {
            let mut sum: Option<Value> = Some(json!(0));
            for item in args.data.prop("items").list().into_iter().flatten() {
                sum = run(|| Some(add(&sum, item.prop("price"))));
            }
            sum
        })
        .to_number()
            / args.data.prop("items").length().to_number())
        .to_json()
    } else {
        Some(json!(0))
    };
    args.data.assign("average", value);
    args.data.assign(
        "percent",
        format!("{}%", f64::floor(((1.0 / 3.0) * 100.0) + 0.5).to_text()),
    );
    Some(args.data)
}

pub fn values_before_change_58(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut seo: Option<Value> = args.data.prop("seo").defined_or(json!({}));
    let value = seo.prop("title").defined_or(args.data.prop("name"));
    seo.assign("title", value);
    let value = seo.prop("count").truthy_or(3);
    seo.assign("count", value);
    args.data.assign("seo", &seo);
    Some(args.data)
}

pub fn values_before_change_59(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("name").is_truthy();
    args.data.assign("bool", value);
    let value = args.data.prop("missing").to_number();
    args.data.assign("num", value);
    args.data.assign("str", "1,2");
    args.data.assign("cmp", "10".is_above("9"));
    let value = args.data.prop("items").prop(0).prop("price").is_above("1");
    args.data.assign("cmp2", value);
    Some(args.data)
}
