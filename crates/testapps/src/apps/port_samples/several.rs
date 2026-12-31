use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{Append, Assign, Js, Map, Prop, add, from_entries, join_lists, pair, run},
    json,
};

fn parted(items: Option<&Value>) -> (Option<Value>, Map, Option<Value>) {
    let mut names: Option<Value> = Some(json!([]));
    let mut prices = Map::default();
    for item in items.each().iter() {
        names.append(item.prop("name"));
        let value = add(
            prices.get(item.prop("name")).defined_or(0),
            item.prop("price"),
        );
        prices.set(item.prop("name"), value);
    }
    (
        names.clone(),
        prices,
        items.prop(0).prop("name").defined_or(Value::Null),
    )
}

fn perhaps(items: Option<&Value>, is_on: Option<&Value>) -> (Option<Map>, Option<Value>) {
    if !is_on.is_truthy() {
        return (None, Some(json!(0)));
    }
    let found = Map::new(items.list().map(|items| {
        items
            .iter()
            .map(|item| Some(pair(item.prop("name"), item.prop("price"))))
            .collect::<Value>()
    }));
    (Some(found.clone()), Some(Value::from(found.len())))
}

fn later(tags: Option<&Value>) -> (Option<Value>, Map) {
    let names = {
        let mut items = Vec::new();
        for tag in tags.list().into_iter().flatten() {
            items.push(tag.upper_case().to_json().unwrap_or_default());
        }
        Value::Array(items)
    };
    (
        names.to_json(),
        Map::new(names.list().map(|items| {
            items
                .iter()
                .zip(0i64..)
                .map(|(name, at)| Some(json!([name.to_json(), at])))
                .collect::<Value>()
        })),
    )
}

pub fn several_before_change(args: BeforeChangeArgs) -> Option<Document> {
    let parts = parted(args.data.prop("items"));
    let names = parts.0;
    let mut names_2: Option<Value> = names.clone();
    let mut prices = parts.1;
    let first = parts.2;
    names_2.append("new");
    prices.delete("a");
    Some(
        Document::new()
            .with("names", &names_2)
            .with("prices", from_entries(prices.entries()))
            .with("first", &first),
    )
}

pub fn several_before_change_2(args: BeforeChangeArgs) -> Option<Document> {
    let found = parted(args.data.prop("items"));
    let found_names = found.0;
    let found_prices = found.1;
    Some(Document::new().with("names", &found_names).with(
        "total",
        run(|| {
            let mut sum: Option<Value> = Some(json!(0));
            for own in found_prices.values().list().into_iter().flatten() {
                sum = run(|| Some(add(&sum, own)));
            }
            sum
        }),
    ))
}

pub fn several_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    let parts = perhaps(args.data.prop("items"), args.data.prop("vat"));
    let found = parts.0;
    let count = parts.1;
    let parts_2 = perhaps(args.data.prop("items"), Some(&Value::from(false)));
    let none = parts_2.0;
    Some(
        Document::new()
            .with(
                "found",
                if found.is_some() {
                    Some(join_lists([found.as_ref().map(|own| own.entries())]))
                } else {
                    Some(Value::Null)
                },
            )
            .with("count", &count)
            .with(
                "has",
                (found.as_ref().map(|own| own.contains("a"))).defined_or("no"),
            )
            .with("none", none.as_ref().map(|own| own.len()).defined_or(0)),
    )
}

pub fn several_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    let parts = later(args.data.prop("tags"));
    let names = parts.0;
    let places = parts.1;
    Some(Document::new().with("names", &names).with(
        "places",
        names.list().map(|items| {
            items
                .iter()
                .map(|name| places.get(name).cloned())
                .collect::<Value>()
        }),
    ))
}

pub fn several_before_change_5(args: BeforeChangeArgs) -> Option<Document> {
    let by_name = run(|| {
        Map::new(args.data.prop("items").list().map(|items| {
            items
                .iter()
                .map(|item| Some(json!([item.prop("name").cloned(), item.to_json()])))
                .collect::<Value>()
        }))
    });
    Some(Document::new().with("names", by_name.keys()).with(
        "price",
        by_name.get("a").prop("price").defined_or(Value::Null),
    ))
}

pub fn several_before_change_6(args: BeforeChangeArgs) -> Option<Document> {
    let parts = parted(args.data.prop("items").slice(1, None::<Value>).as_ref());
    let own = parts.1;
    let source = parts.2;
    let first = source.given_or("none");
    Some(
        Document::new()
            .with("size", own.len())
            .with("first", &first),
    )
}

pub fn several_before_change_7(args: BeforeChangeArgs) -> Option<Document> {
    let parts = run(|| {
        let tags = join_lists([args.data.prop("tags").cloned(), Some(json!(["x", "x"]))]);
        let mut counts = Map::default();
        for tag in tags.each().iter() {
            let value = add(counts.get(tag).defined_or(0), 1);
            counts.set(tag, value);
        }
        (counts, args.data.prop("name").cloned())
    });
    let counts = parts.0;
    let name = parts.1;
    Some(
        Document::new()
            .with("counts", from_entries(counts.entries()))
            .with("name", &name),
    )
}
