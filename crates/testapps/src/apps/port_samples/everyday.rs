use cargohold::{
    BeforeChangeArgs, Document, Error, Result, Value,
    js::{
        Append, Assign, Js, Map, Prop, Set, Take, add, empty_list, entries, from_entries, iso_date,
        join_lists, keys, largest, numbers, objects_mut, parse_int, parse_json, pattern, run,
        smallest, stringify, sum_of, time_of, to_fixed, values, without,
    },
    json,
};

fn rounded(value: Option<&Value>, places: Option<&Value>) -> Option<Value> {
    let places = places.given_or(2);
    (((sum_of(value, f64::EPSILON) * f64::powf(10.0, places.to_number())) + 0.5).floor()
        / f64::powf(10.0, places.to_number()))
    .to_json()
}

fn unique_by(list: Option<&Value>, key: Option<&Value>) -> Option<Value> {
    let mut seen = Set::default();
    list.list().map(|items| {
        items
            .iter()
            .filter(|item| {
                !seen.contains(item.prop(&key.to_text())) && {
                    seen.add(item.prop(&key.to_text()));
                    true
                }
            })
            .cloned()
            .collect::<Value>()
    })
}

pub fn everyday_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut current: Option<Value> = args.data.prop("items").cloned();
    let previous = current.clone();
    current = Some(join_lists([current.clone(), Some(json!([{ "id": 5 }]))]));
    args.data.assign("before", previous.length());
    args.data.assign("after", current.length());
    Some(args.data)
}

pub fn everyday_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut node: Option<Value> = args.data.prop("content").prop("root").cloned();
    let mut depth: Option<Value> = Some(json!(0));
    while node.is_truthy()
        && node.prop("children").is_truthy()
        && node.prop("children").length().is_truthy()
    {
        let next = node.prop("children").prop(0).cloned();
        node = next.clone();
        depth = Some(add(&depth, 1));
    }
    args.data.assign("depth", &depth);
    Some(args.data)
}

pub fn everyday_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut queue: Option<Value> = Some(json!([args.data.prop("content").prop("root").cloned()]));
    let mut types: Option<Value> = Some(json!([]));
    while queue.length().to_number() > 0.0 {
        let node = queue.take_first();
        types.append(node.prop("type"));
        if node.prop("children").is_truthy() {
            queue.append_all(node.prop("children"));
        }
    }
    args.data.assign("types", &types);
    Some(args.data)
}

pub fn everyday_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut queue: Option<Value> = Some(json!([args.data.prop("content").prop("root").cloned()]));
    let mut types: Option<Value> = Some(json!([]));
    let mut i: Option<Value> = Some(json!(0));
    while i.is_below(queue.length()) {
        types.append(queue.prop(&i.to_text()).prop("type"));
        for child in queue
            .prop(&i.to_text())
            .prop("children")
            .defined_or(json!([]))
            .each()
            .into_owned()
        {
            queue.append(&child);
        }
        i = Some(add(&i, 1));
    }
    args.data.assign("types", &types);
    Some(args.data)
}

pub fn everyday_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut groups = Document::new();
    for item in args.data.prop("items").list().into_iter().flatten() {
        if !groups.prop(&item.prop("name").to_text()).is_truthy() {
            groups.assign(&item.prop("name").to_text(), json!([]));
        }
        groups.append_at(&[&item.prop("name").to_text()], item.prop("id"));
    }
    args.data.assign("groups", &groups);
    Some(args.data)
}

pub fn everyday_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut groups = Document::new();
    for item in args.data.prop("items").each().iter() {
        let value = groups
            .prop(&item.prop("name").to_text())
            .defined_or(json!({ "count": 0, "ids": [] }));
        groups.assign(&item.prop("name").to_text(), value);
        let value = add(groups.prop(&item.prop("name").to_text()).prop("count"), 1);
        groups.assign_at(&[&item.prop("name").to_text(), "count"], value);
        groups.append_at(&[&item.prop("name").to_text(), "ids"], item.prop("id"));
    }
    args.data.assign("groups", values(&groups));
    Some(args.data)
}

pub fn everyday_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let groups = run(|| {
        let mut acc: Option<Value> = Some(json!({}));
        for item in args.data.prop("items").list().into_iter().flatten() {
            acc = run(|| {
                let key = item.prop("id").to_text();
                if !acc.prop(&key).is_truthy() {
                    acc.assign(&key, json!([]));
                }
                acc.append_at(&[&key], item.prop("name"));
                acc
            });
        }
        acc
    });
    args.data.assign("groups", &groups);
    Some(args.data)
}

pub fn everyday_before_change_8(mut args: BeforeChangeArgs) -> Option<Document> {
    let tags = args.data.prop("tags").given_or(json!([]));
    let second = tags.prop(1).given_or("none");
    let others = tags.slice(2, None::<Value>);
    let value = Some(Value::from(
        Document::new()
            .with("first", tags.prop(0))
            .with("second", &second)
            .with("others", &others)
            .with("count", args.data.prop("items").length().defined_or(0)),
    ));
    args.data.assign("summary", value);
    Some(args.data)
}

pub fn everyday_before_change_9(mut args: BeforeChangeArgs) -> Option<Document> {
    for i in (0..=(args.data.prop("items").length().to_number() - 1.0).max(-1.0) as i64).rev() {
        if args.data.prop("items").prop(i).prop("price").is(0) {
            args.data.splice_at(&["items"], i, 1, Value::Null);
        }
    }
    let value = args.data.prop("items").length();
    args.data.assign("left", value);
    Some(args.data)
}

pub fn everyday_before_change_10(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut text: Option<Value> = Some(Value::from(""));
    for i in (0..args.data.prop("tags").length().to_number().ceil() as i64).step_by(2) {
        text = Some(add(&text, args.data.prop("tags").prop(i)));
    }
    args.data.assign("text", &text);
    Some(args.data)
}

pub fn everyday_before_change_11(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut swap: Option<Value> = Some(join_lists([args.data.prop("tags").cloned()]));
    if swap.length().to_number() > 1.0 {
        let last = swap.prop(swap.length().to_number() - 1.0).cloned();
        let value = swap.prop(0).cloned();
        swap.assign(&(swap.length().to_number() - 1.0).to_text(), value);
        swap.assign("0", &last);
    }
    args.data.assign("swapped", &swap);
    Some(args.data)
}

pub fn everyday_before_change_12(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut a: Option<Value> = Some(json!(1));
    let mut b: Option<Value> = Some(json!(2));
    let value = b.clone();
    let value_2 = a.clone();
    a = value;
    b = value_2;
    args.data.assign("pair", json!([a.clone(), b.clone()]));
    Some(args.data)
}

pub fn everyday_before_change_13(mut args: BeforeChangeArgs) -> Option<Document> {
    let slug = args
        .data
        .prop("name")
        .to_text()
        .normalized("NFD")
        .replaced(pattern!(r"[\u0300-\u036f]", "g"), "")
        .lower_case()
        .trimmed()
        .replaced(pattern!(r"\s+", "g"), "-")
        .replaced(pattern!(r"[^\w-]+", "g"), "")
        .replaced(pattern!("--+", "g"), "-");
    args.data.assign("slug", &slug);
    Some(args.data)
}

pub fn everyday_before_change_14(mut args: BeforeChangeArgs) -> Option<Document> {
    let total = run(|| {
        let mut sum: Option<Value> = Some(json!(0));
        for item in args.data.prop("items").list().into_iter().flatten() {
            sum = run(|| {
                let quantity = item.prop("quantity").truthy_or(1);
                if item.prop("isMain").is_truthy() {
                    return sum;
                }
                Some(add(
                    sum.kept_number(),
                    item.prop("price").to_number() * quantity.to_number(),
                ))
            });
        }
        sum
    });
    args.data.assign(
        "total",
        ((total.kept_number().to_number() * 100.0) + 0.5).floor() / 100.0,
    );
    Some(args.data)
}

pub fn everyday_before_change_15(mut args: BeforeChangeArgs) -> Option<Document> {
    let min = smallest(numbers(args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| item.prop("price").cloned())
            .collect::<Value>()
    })));
    let max = largest(
        numbers(args.data.prop("items").list().map(|items| {
            items
                .iter()
                .map(|item| item.prop("price").cloned())
                .collect::<Value>()
        }))
        .into_iter()
        .chain([5.0]),
    );
    args.data
        .assign("range", format!("{} - {}", min.to_text(), max.to_text()));
    Some(args.data)
}

pub fn everyday_before_change_16(mut args: BeforeChangeArgs) -> Option<Document> {
    let by_id = Map::new(args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| Some(json!([item.prop("id").cloned(), item.to_json()])))
            .collect::<Value>()
    }));
    args.data
        .assign("found", by_id.get(1).prop("name").defined_or("nothing"));
    args.data.assign("ids", by_id.keys());
    args.data.assign("size", by_id.len());
    Some(args.data)
}

pub fn everyday_before_change_17(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut unique: Option<Value> = Some(
        Set::new(args.data.prop("items").list().map(|items| {
            items
                .iter()
                .map(|item| item.prop("id").cloned())
                .collect::<Value>()
        }))
        .values(),
    );
    args.data.assign(
        "unique",
        unique.rearrange(|list| list.sorted(|a, b| a.to_number() - b.to_number())),
    );
    args.data.assign("has", unique.includes(1));
    Some(args.data)
}

pub fn everyday_before_change_18(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut parts: Option<Value> = args.data.prop("name").truthy_or("").split(" ");
    args.data.assign(
        "initials",
        parts
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|part| part.prop(0).upper_case().to_json())
                    .collect::<Value>()
            })
            .list()
            .map(|items| {
                items
                    .iter()
                    .filter(|item| item.is_truthy())
                    .cloned()
                    .collect::<Value>()
            })
            .join(""),
    );
    args.data.assign("last", parts.take_last());
    args.data.assign("rest", parts.length());
    Some(args.data)
}

pub fn everyday_before_change_19(mut args: BeforeChangeArgs) -> Option<Document> {
    let clean = from_entries(
        entries(args.data.prop("items").prop(0))
            .list()
            .map(|items| {
                items
                    .iter()
                    .filter(|item| !item.prop(1).is_null() && !item.prop(0).is("names"))
                    .cloned()
                    .collect::<Value>()
            }),
    );
    args.data.assign("clean", &clean);
    Some(args.data)
}

pub fn everyday_before_change_20(mut args: BeforeChangeArgs) -> Option<Document> {
    let clean = run(|| {
        let mut result: Option<Value> = Some(json!({}));
        for key in keys(args.data.prop("items").prop(0))
            .list()
            .map(|items| {
                items
                    .iter()
                    .filter(|key| !["names", "id"].iter().any(|item| key.is(item)))
                    .cloned()
                    .collect::<Value>()
            })
            .list()
            .into_iter()
            .flatten()
        {
            result = run(|| {
                result.assign(
                    &key.to_text(),
                    args.data.prop("items").prop(0).prop(&key.to_text()),
                );
                result
            });
        }
        result
    });
    args.data.assign("clean", &clean);
    Some(args.data)
}

pub fn everyday_before_change_21(mut args: BeforeChangeArgs) -> Option<Document> {
    if args.data.prop("items").prop(0).prop("id").type_of() == "string" {
        args.data.assign("kind", "text");
    } else if args.data.prop("items").prop(0).prop("id").type_of() == "number" {
        let value = if args.data.prop("items").prop(0).prop("id").to_number() > 0.0 {
            "positive"
        } else {
            "zero"
        };
        args.data.assign("kind", value);
    } else {
        args.data.assign("kind", "other");
    }
    Some(args.data)
}

pub fn everyday_before_change_22(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .zip(0i64..)
            .map(|(item, index)| {
                Some(Value::from(
                    Document::new()
                        .with_all(item)
                        .with("position", (index as f64) + 1.0)
                        .with(
                            "isLast",
                            index.is(args.data.prop("items").length().to_number() - 1.0),
                        ),
                ))
            })
            .collect::<Value>()
    });
    args.data.assign("items", value);
    Some(args.data)
}

pub fn everyday_before_change_23(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .zip(0i64..)
            .filter(|&(item, index)| {
                items
                    .list()
                    .and_then(|items| {
                        items
                            .iter()
                            .position(|other| other.prop("name").is(item.prop("name")))
                    })
                    .map_or(-1, |at| at as i64)
                    == index
            })
            .map(|(item, _)| item)
            .cloned()
            .collect::<Value>()
    });
    args.data.assign("items", value);
    Some(args.data)
}

pub fn everyday_before_change_24(mut args: BeforeChangeArgs) -> Option<Document> {
    let index = args
        .data
        .prop("items")
        .list()
        .and_then(|items| {
            items
                .iter()
                .position(|item| item.prop("isMain").is_truthy())
        })
        .map_or(-1, |at| at as i64);
    if index > -1 {
        let source = args.data.splice_at(&["items"], index, 1, Value::Null);
        args.data
            .splice_at(&["items"], 0, 0, json!([source.prop(0).cloned()]));
    }
    Some(args.data)
}

pub fn everyday_before_change_25(mut args: BeforeChangeArgs) -> Option<Document> {
    let main_at = args
        .data
        .prop("items")
        .list()
        .and_then(|items| {
            items
                .iter()
                .position(|item| item.prop("isMain").is_truthy())
        })
        .map_or(-1, |at| at as i64);
    if args.data.prop("items").prop(main_at).is_truthy() {
        let value = args
            .data
            .prop("items")
            .prop(main_at)
            .prop("price")
            .to_number()
            * 2.0;
        args.data
            .assign_at(&["items", &main_at.to_string(), "price"], value);
        args.data
            .append_at(&["items", &main_at.to_string(), "names"], "main");
    }
    Some(args.data)
}

pub fn everyday_before_change_26(mut args: BeforeChangeArgs) -> Option<Document> {
    let item = args.data.prop("items").at(-1);
    args.data.assign("lastName", item.prop("name"));
    args.data
        .assign("hasNames", item.prop("names").length().is_truthy());
    Some(args.data)
}

pub fn everyday_before_change_27(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut count: Option<Value> = Some(json!(0));
    count = Some(add(&count, 1));
    args.data.assign(
        "first",
        run(|| {
            count = Some(add(&count, 2));
            count.clone()
        }),
    );
    args.data.assign(
        "second",
        run(|| {
            count = Some(add(&count, 1));
            count.clone()
        }),
    );
    Some(args.data)
}

pub fn everyday_before_change_28(mut args: BeforeChangeArgs) -> Option<Document> {
    for item in objects_mut(args.data.place_at(&["items"])) {
        let value = format!("{}!", item.prop("name").to_text());
        item.assign("name", value);
    }
    Some(args.data)
}

pub fn everyday_before_change_29(mut args: BeforeChangeArgs) -> Option<Document> {
    for item in objects_mut(args.data.place_at(&["items"])) {
        item.assign("touched", true);
    }
    Some(args.data)
}

pub fn everyday_before_change_30(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = run(|| {
        let mut sum: Option<Value> = Some(json!(0));
        for item in args.data.prop("items").list().into_iter().flatten() {
            sum = run(|| Some(add(&sum, item.prop("price").to_number().truthy_or(0))));
        }
        sum
    });
    args.data.assign("prices", value);
    let value = run(|| {
        let mut sum: Option<Value> = Some(json!(0));
        for item in args.data.prop("items").list().into_iter().flatten() {
            sum = run(|| Some(add(&sum, item.prop("quantity").to_number().truthy_or(0))));
        }
        sum
    });
    args.data.assign("amounts", value);
    Some(args.data)
}

pub fn everyday_before_change_31(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut result: Option<Value> = None;
    if args.data.prop("tags").length().is_truthy() {
        result = args.data.prop("tags").prop(0).cloned();
    }
    args.data.assign("result", &result);
    args.data.assign("isMissing", result.is_undefined());
    Some(args.data)
}

pub fn everyday_before_change_32(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut seo = Document::new()
        .with_all(args.data.prop("seo"))
        .with("title", args.data.prop("name"));
    if seo.prop("title").length().to_number() > 3.0 {
        let value = seo.prop("title").slice(0, 3);
        seo.assign("short", value);
    }
    args.data.assign("seo", &seo);
    Some(args.data)
}

pub fn everyday_before_change_33(mut args: BeforeChangeArgs) -> Option<Document> {
    let lines = args.data.prop("lines").defined_or(json!([]));
    let mut done: Option<Value> = Some(json!(0));
    for line in lines.each().iter() {
        if line.prop("checked").is(false) {
            continue;
        }
        if done.to_number() >= 1.0 {
            break;
        }
        done = Some(add(&done, 1));
    }
    args.data.assign("done", &done);
    Some(args.data)
}

pub fn everyday_before_change_34(mut args: BeforeChangeArgs) -> Option<Document> {
    let matrix = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                item.prop("names").truthy_or(json!([])).list().map(|items| {
                    items
                        .iter()
                        .map(|name| name.length().to_json())
                        .collect::<Value>()
                })
            })
            .collect::<Value>()
    });
    args.data.assign("flat", matrix.flat());
    args.data.assign(
        "sum",
        run(|| {
            let mut a: Option<Value> = Some(json!(0));
            for b in matrix.flat().list().into_iter().flatten() {
                a = run(|| Some(add(&a, b)));
            }
            a
        }),
    );
    Some(args.data)
}

pub fn everyday_before_change_35(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = iso_date(time_of(args.data.prop("start")))
        .split("T")
        .prop(0)
        .cloned();
    args.data.assign("day", value);
    Some(args.data)
}

pub fn everyday_before_change_36(mut args: BeforeChangeArgs) -> Option<Document> {
    let words = args.data.prop("name").split("").list().map(|items| {
        items
            .iter()
            .filter(|letter| pattern!("[a-z]", "i").test(letter))
            .cloned()
            .collect::<Value>()
    });
    args.data.assign("letters", words.length());
    args.data.assign(
        "minutes",
        largest([1.0, (words.length().to_number() / 200.0).ceil()]),
    );
    Some(args.data)
}

pub fn everyday_before_change_37(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.rearrange_at(&["items"], |list| {
        list.sorted(|a, b| {
            if a.prop("price").is_above(b.prop("price")) {
                1.0
            } else {
                if a.prop("price").is_below(b.prop("price")) {
                    -1.0
                } else {
                    0.0
                }
            }
        })
    });
    Some(args.data)
}

pub fn everyday_before_change_38(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = join_lists([args.data.prop("items").cloned()])
        .sorted(|a, b| b.prop("price").to_number() - a.prop("price").to_number())
        .slice(0, 2);
    args.data.assign("items", value);
    Some(args.data)
}

pub fn everyday_before_change_39(mut args: BeforeChangeArgs) -> Option<Document> {
    let status = if args.data.prop("items").length().to_number() > 1.0 {
        (if args.data.prop("tags").length().is_truthy() {
            "full"
        } else {
            "half"
        })
        .to_string()
    } else {
        "empty".to_string()
    };
    args.data.assign("status", &status);
    Some(args.data)
}

pub fn everyday_before_change_40(mut args: BeforeChangeArgs) -> Option<Document> {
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
                .filter(|&(tag, index)| tag.is_truthy() && items.index_of(tag).is(index))
                .map(|(tag, _)| tag)
                .cloned()
                .collect::<Value>()
        });
    args.data.assign("tags", value);
    Some(args.data)
}

pub fn everyday_before_change_41(mut args: BeforeChangeArgs) -> Option<Document> {
    if !args.data.prop("items").length().is_truthy() {
        return Some(args.data);
    }
    let source = args.data.prop("items").cloned();
    let source_2 = source.prop(0).cloned();
    let others = without(&source_2, &["name"]);
    args.data.assign("name", source_2.prop("name"));
    args.data.assign("others", &others);
    Some(args.data)
}

pub fn everyday_before_change_42(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data
        .assign("values", json!({ "a": 1, "b": null, "d": "" }));
    args.data
        .assign("keys", keys(json!({ "a": 1, "b": null, "d": "" })).length());
    args.data.assign(
        "present",
        values(json!({ "a": 1, "b": null, "d": "" }))
            .list()
            .map(|items| {
                items
                    .iter()
                    .filter(|value| !value.is_nullish())
                    .cloned()
                    .collect::<Value>()
            })
            .length(),
    );
    Some(args.data)
}

pub fn everyday_before_change_43(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let text = stringify(
        Document::new()
            .with("name", args.data.prop("name"))
            .with("tags", args.data.prop("tags")),
    );
    args.data.assign("text", &text);
    args.data.assign("copy", parse_json(&text)?.prop("tags"));
    Ok(Some(args.data))
}

pub fn everyday_before_change_44(mut args: BeforeChangeArgs) -> Option<Document> {
    let now = args.data.prop("vat").defined_or(1);
    let mut rate: Option<Value> = now;
    rate = (rate.to_number() * 100.0).to_json();
    rate = (rate.to_number() - 1.0).to_json();
    rate = (rate.to_number() / 2.0).to_json();
    args.data.assign("rate", to_fixed(rate.to_number(), 1));
    Some(args.data)
}

pub fn everyday_before_change_45(mut args: BeforeChangeArgs) -> Option<Document> {
    for (item, index) in objects_mut(args.data.place_at(&["items"])).zip(0i64..) {
        item.assign("order", index);
        for name in item.prop("names").list().cloned().unwrap_or_default() {
            if name.length().to_number() > 2.0 {
                item.assign("long", &name);
            }
        }
    }
    Some(args.data)
}

pub fn everyday_before_change_46(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut errors: Option<Value> = Some(json!([]));
    if !args.data.prop("name").is_truthy() {
        errors.append("name");
    }
    if args.data.prop("items").list().is_some_and(|items| {
        items
            .iter()
            .any(|item| item.prop("price").to_number() < 0.0)
    }) {
        errors.append("price");
    }
    args.data.assign("errors", &errors);
    args.data.assign("valid", errors.length().is(0));
    Some(args.data)
}

pub fn everyday_before_change_47(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut index: Option<Value> = Some(json!(0));
    let mut letters: Option<Value> = Some(json!([]));
    loop {
        letters.append(args.data.prop("name").prop(&index.to_text()));
        index = Some(add(&index, 1));
        if !index.to_number().is_below(3.0) {
            break;
        }
    }
    args.data.assign("letters", &letters);
    Some(args.data)
}

pub fn everyday_before_change_48(mut args: BeforeChangeArgs) -> Option<Document> {
    let target = args.data.prop("items").prop(0);
    let others = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .filter(|item| !item.is(target))
            .cloned()
            .collect::<Value>()
    });
    args.data.assign("others", others.length());
    Some(args.data)
}

pub fn everyday_before_change_49(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args
        .data
        .prop("items")
        .concat(json!({ "id": 99 }))
        .reversed();
    args.data.assign("items", value);
    Some(args.data)
}

pub fn everyday_before_change_50(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(
                    Document::new().with_all(item).with(
                        "label",
                        json!({ "b": "Bee", "a": "Ay" })
                            .prop(&item.prop("name").to_text())
                            .cloned()
                            .defined_or("None"),
                    ),
                ))
            })
            .collect::<Value>()
    });
    args.data.assign("items", value);
    Some(args.data)
}

pub fn everyday_before_change_51(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "one",
        run(|| {
            let mut value: Option<Value> = Some(json!(1));
            value = Some(add(&value, 1));
            Some(Value::from(Document::new().with("value", &value)))
        })
        .prop("value"),
    );
    let value = run(|| {
        let mut value: Option<Value> = args.data.prop("vat").truthy_or(0);
        value = Some(add(&value, 1));
        Some(Value::from(Document::new().with("value", &value)))
    })
    .prop("value")
    .cloned();
    args.data.assign("two", value);
    Some(args.data)
}

pub fn everyday_before_change_52(mut args: BeforeChangeArgs) -> Option<Document> {
    if let Err(error) = run(|| -> Result<_> {
        if !args.data.prop("name").is_truthy() {
            return Err(Error::internal("No name").with_name("Error"));
        }
        args.data.assign("ok", true);
        Ok(())
    }) {
        args.data.assign("ok", false);
        args.data.assign("message", &error.message);
    }
    Some(args.data)
}

pub fn everyday_before_change_53(mut args: BeforeChangeArgs) -> Option<Document> {
    for item in objects_mut(args.data.place_at(&["items"])) {
        match run(|| -> Result<_> {
            if item.prop("price").to_number() > 5.0 {
                return Ok(());
            }
            let value = parse_json(item.prop("name"))?;
            item.assign("json", value);
            Ok(())
        }) {
            Ok(()) => {}
            Err(_) => {
                item.assign("json", Value::Null);
            }
        }
    }
    Some(args.data)
}

pub fn everyday_before_change_54(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = run(|| {
        let others = join_lists([Some(json!(["name"])), Some(json!(["vat"]))]);
        others.list().map(|items| {
            items
                .iter()
                .map(|key| args.data.prop(&key.to_text()).cloned())
                .collect::<Value>()
        })
    });
    args.data.assign("picked", value);
    Some(args.data)
}

pub fn everyday_before_change_55(mut args: BeforeChangeArgs) -> Option<Document> {
    let is_equal =
        stringify(args.data.prop("items").prop(0)).is(stringify(args.data.prop("items").prop(1)));
    args.data.assign("isEqual", is_equal);
    Some(args.data)
}

pub fn everyday_before_change_56(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut total: Option<Value> = Some(json!(0));
    for i in 0..args.data.prop("items").length().to_number().ceil() as i64 {
        total = Some(add(&total, args.data.prop("items").prop(i).prop("price")));
    }
    args.data.assign("total", &total);
    Some(args.data)
}

pub fn everyday_before_change_57(mut args: BeforeChangeArgs) -> Option<Document> {
    let source = args
        .data
        .prop("items")
        .prop(0)
        .prop("names")
        .given_or(json!([]));
    let value = args.data.prop("items").prop(0).prop("id").cloned();
    args.data.assign("firstId", value);
    args.data.assign("firstName", source.prop(0));
    Some(args.data)
}

pub fn everyday_before_change_58(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = if args.data.prop("vat").is_truthy() {
        format!(
            "{}%",
            to_fixed(args.data.prop("vat").to_number() * 100.0, 2)
        )
    } else {
        "-".to_string()
    };
    args.data.assign("label", value);
    let value = args.data.prop("items").list().is_some_and(|items| {
        items
            .iter()
            .any(|item| item.prop("price").to_number() >= 10.0)
    }) || args
        .data
        .prop("tags")
        .list()
        .is_some_and(|items| items.iter().all(|tag| tag.length().is(1)));
    args.data.assign("big", value);
    Some(args.data)
}

pub fn everyday_before_change_59(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = run(|| {
        let mut result: Option<Value> = Some(json!([]));
        let mut i: Option<Value> = Some(json!(0));
        while i.is_below(args.data.prop("tags").length()) {
            result.append(args.data.prop("tags").slice(&i, add(&i, 2)));
            i = Some(add(&i, 2));
        }
        result
    });
    args.data.assign("chunks", value);
    Some(args.data)
}

pub fn everyday_before_change_60(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign(
        "range",
        empty_list((5.0 - 2.0) + 1.0).list().map(|items| {
            items
                .iter()
                .zip(0i64..)
                .map(|(_, i)| (2.0 + (i as f64)).to_json())
                .collect::<Value>()
        }),
    );
    Some(args.data)
}

pub fn everyday_before_change_61(mut args: BeforeChangeArgs) -> Option<Document> {
    let value_2 = {
        let mut items = Vec::new();
        for value in args.data.prop("tags").list().into_iter().flatten() {
            let number = parse_int(value, 10);
            items.push(
                (if number.is_nan() {
                    Some(Value::Null)
                } else {
                    number.to_json()
                })
                .unwrap_or_default(),
            );
        }
        Value::Array(items)
    };
    args.data.assign("numbers", value_2);
    Some(args.data)
}

pub fn everyday_before_change_62(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut found: Option<Value> = Some(Value::Null);
    for item in args.data.prop("items").list().into_iter().flatten() {
        if item.prop("id").is(1) {
            found = item.to_json();
        }
    }
    args.data.assign(
        "found",
        if found.is_truthy() {
            found.prop("name").cloned()
        } else {
            Some(Value::from("none"))
        },
    );
    Some(args.data)
}

pub fn everyday_before_change_63(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut stack: Option<Value> = Some(json!([]));
    for tag in args.data.prop("tags").each().iter() {
        if stack.length().is_truthy() && stack.prop(stack.length().to_number() - 1.0).is(tag) {
            stack.take_last();
        } else {
            stack.append(tag);
        }
    }
    args.data.assign("stack", &stack);
    Some(args.data)
}

pub fn everyday_before_change_64(_: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "prices",
                json!([1.005, 2.345, -1.5, (0.1 + 0.2), 12345.6789])
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|price| rounded(Some(price), None))
                            .collect::<Value>()
                    }),
            )
            .with("exact", rounded(Some(&json!(2.55555)), Some(&json!(3)))),
    )
}

pub fn everyday_before_change_65(args: BeforeChangeArgs) -> Option<Document> {
    let source = args.data.prop("name").split(" ").slice(0, 2);
    Some(
        Document::new()
            .with("first", source.prop(0))
            .with("second", source.prop(1))
            .with("all", Js::split(&"a b c", " ").slice(0, 2))
            .with("one", Js::split(&"a-b", "-").slice(0, 1).prop(0)),
    )
}

pub fn everyday_before_change_66(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "names",
                unique_by(args.data.prop("items"), Some(&Value::from("name")))
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|item| item.prop("id").cloned())
                            .collect::<Value>()
                    }),
            )
            .with(
                "count",
                unique_by(args.data.prop("items"), Some(&Value::from("id"))).length(),
            ),
    )
}
