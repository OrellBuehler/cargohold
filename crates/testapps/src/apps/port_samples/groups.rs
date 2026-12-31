use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{Assign, Js, Map, Prop, Set, Take, add, join_lists, run},
    json,
};

fn add_2(groups: &mut Map, key: Option<&Value>, value: Option<&Value>) {
    let mut own: Option<Value> = groups.get(key).defined_or(Set::default().kept());
    own.add_item(value);
    groups.set(key, &own);
}

pub fn groups_before_change(args: BeforeChangeArgs) -> Option<Document> {
    let mut names = Map::default();
    for item in args.data.prop("items").each().iter() {
        let mut own: Option<Value> = names
            .get(if item.prop("price").to_number() > 1.0 {
                "high"
            } else {
                "low"
            })
            .defined_or(Set::default().kept());
        own.add_item(item.prop("name"));
        own.add_item(item.prop("name"));
        names.set(
            if item.prop("price").to_number() > 1.0 {
                "high"
            } else {
                "low"
            },
            &own,
        );
    }
    Some(Document::new().with(
        "groups",
        names.entries().list().map(|items| {
            items
                .iter()
                .map(|item_2| {
                    Some(Value::from(
                        Document::new()
                            .with("key", item_2.prop(0))
                            .with("names", join_lists([item_2.prop(1).cloned()]))
                            .with("size", item_2.prop(1).prop("size")),
                    ))
                })
                .collect::<Value>()
        }),
    ))
}

pub fn groups_before_change_2(args: BeforeChangeArgs) -> Option<Document> {
    let mut names = Map::default();
    for tag in args.data.prop("tags").each().iter() {
        add_2(&mut names, tag.slice(0, 1).as_ref(), Some(tag));
    }
    add_2(
        &mut names,
        Some(&Value::from("z")),
        Some(&Value::from("last")),
    );
    let all = names.entries().list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(format!(
                    "{}:{}",
                    item.prop(0).to_text(),
                    join_lists([item.prop(1).cloned()]).join("+").to_text()
                )))
            })
            .collect::<Value>()
    });
    Some(
        Document::new()
            .with("all", &all)
            .with(
                "isKnown",
                names.get("z").if_present(|value| value.has_item("last")),
            )
            .with(
                "other",
                names.get("y").if_present(|value| value.has_item("last")),
            ),
    )
}

pub fn groups_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    let mut prices = Map::default();
    for item in args.data.prop("items").each().iter() {
        if !prices.contains(item.prop("price")) {
            prices.set(item.prop("price"), Set::default().kept());
        }
        prices
            .get_mut(item.prop("price"))
            .add_item(item.prop("name"));
    }
    run(|| {
        let mut all: Option<Value> = Some(json!({}));
        for own in prices
            .entries()
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|item_2| {
                        Some(Value::from(
                            Document::new()
                                .with("price", item_2.prop(0))
                                .with("names", join_lists([item_2.prop(1).cloned()])),
                        ))
                    })
                    .collect::<Value>()
            })
            .list()
            .into_iter()
            .flatten()
        {
            all = run(|| {
                Some(Value::from(Document::new().with_all(&all).with(
                    &format!("price-{}", own.prop("price").to_text()),
                    own.prop("names"),
                )))
            });
        }
        all
    })
    .object()
}

pub fn groups_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    let mut names = Map::new(json!([json!([
        "a",
        Set::new(json!(["x", "y", args.data.prop("name").cloned()])).kept()
    ])]));
    names.get_mut("a").delete_item("x");
    let left = names.get("a").prop("size").cloned();
    names.get_mut("a").clear_items();
    Some(
        Document::new()
            .with("left", &left)
            .with("none", names.get("a").prop("size")),
    )
}

pub fn groups_before_change_5(args: BeforeChangeArgs) -> Option<Document> {
    let mut by_kind = Document::new();
    for item in args.data.prop("items").each().iter() {
        let value = by_kind
            .prop(if item.prop("name").is_truthy() {
                "named"
            } else {
                "other"
            })
            .defined_or(Set::default().kept());
        by_kind.assign(
            if item.prop("name").is_truthy() {
                "named"
            } else {
                "other"
            },
            value,
        );
        by_kind.add_item_at(
            &[if item.prop("name").is_truthy() {
                "named"
            } else {
                "other"
            }],
            item.prop("name").to_text(),
        );
    }
    Some(
        Document::new()
            .with(
                "named",
                join_lists([by_kind.prop("named").defined_or(json!([]))]),
            )
            .with(
                "others",
                if by_kind.prop("other").is_truthy() {
                    by_kind.prop("other").prop("size").cloned()
                } else {
                    Some(Value::Null)
                },
            ),
    )
}

pub fn groups_before_change_6(args: BeforeChangeArgs) -> Option<Document> {
    let mut state = Document::new()
        .with("seen", Set::default().kept())
        .with("count", 0);
    for tag in join_lists([
        args.data.prop("tags").cloned(),
        args.data.prop("tags").cloned(),
    ])
    .each()
    .iter()
    {
        if state.prop("seen").has_item(tag) {
            continue;
        }
        state.add_item_at(&["seen"], tag);
        let value = add(state.prop("count"), 1);
        state.assign("count", value);
    }
    Some(
        Document::new()
            .with("seen", join_lists([state.prop("seen").cloned()]))
            .with("count", state.prop("count")),
    )
}
