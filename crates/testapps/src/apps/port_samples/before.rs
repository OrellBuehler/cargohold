use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{
        Append, Assign, Held, Js, Map, Prop, Shared, Take, add, join_lists, objects_mut, run,
        without,
    },
    json,
};

fn lock_calls() -> Held<Option<Value>> {
    static CALLS: Shared<Option<Value>> = Shared::new(|| Some(json!([])));
    CALLS.lock()
}

fn lock_known() -> Held<Map> {
    static KNOWN: Shared<Map> = Shared::new(Map::default);
    KNOWN.lock()
}

fn call(calls: &mut Option<Value>, name: Option<&Value>) -> Option<Value> {
    calls.append(name);
    name.cloned()
}

fn number_of(known: &mut Map, name: Option<&Value>) -> Option<Value> {
    let next = known.len();
    if !known.contains(name) {
        known.set(name, next);
    }
    known.get(name).cloned()
}

fn called(calls: &mut Option<Value>) -> Option<Value> {
    let all = join_lists([calls.clone()]);
    calls.assign("length", 0);
    all.to_json()
}

pub fn before_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let old = args.data.prop("name").cloned();
    let value = format!("{}!", args.data.prop("name").to_text());
    args.data.assign("name", value);
    args.data.assign("old", &old);
    Some(args.data)
}

pub fn before_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let name = args.data.prop("name").cloned();
    let vat = args.data.prop("vat").given_or(name.length());
    args.data.assign("name", "new");
    Some(
        Document::new()
            .with("name", &name)
            .with("now", args.data.prop("name"))
            .with("vat", &vat),
    )
}

pub fn before_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let old = args.data.prop("items").cloned();
    let source = args.data.prop("items").prop(0).cloned();
    let rest = without(&source, &["price"]);
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(
                    Document::new()
                        .with_all(item)
                        .with("price", item.prop("price").to_number() * 2.0),
                ))
            })
            .collect::<Value>()
    });
    args.data.assign("items", value);
    Some(
        Document::new()
            .with("first", source.prop("price"))
            .with("items", args.data.prop("items"))
            .with("old", &old)
            .with("rest", &rest),
    )
}

pub fn before_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    for item in objects_mut(args.data.place_at(&["items"])) {
        let price = item.prop("price").cloned();
        item.assign("price", 0);
        item.assign("old", &price);
    }
    for item_2 in objects_mut(args.data.place_at(&["items"])) {
        let names = item_2.prop("names").cloned();
        item_2.assign("names", join_lists([names.clone()]).reversed());
        item_2.assign("count", names.length());
    }
    Some(args.data)
}

pub fn before_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    let first = args.data.prop("tags").prop(0).cloned();
    let second = args.data.prop("tags").prop(1).given_or("none");
    let others = args.data.prop("tags").slice(2, None::<Value>);
    args.data.assign_at(&["tags", "0"], &second);
    args.data.assign_at(&["tags", "1"], &first);
    let length = args.data.prop("tags").length();
    args.data.assign_at(&["tags", "length"], 1);
    Some(
        Document::new()
            .with("first", &first)
            .with("length", length)
            .with("others", &others)
            .with("second", &second)
            .with("tags", args.data.prop("tags")),
    )
}

pub fn before_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "item",
                run(|| {
                    let item = args.data.prop("items").prop(0).cloned();
                    args.data
                        .assign_at(&["items", "0"], json!({ "name": "new" }));
                    item.prop("name").cloned()
                }),
            )
            .with(
                "name",
                run(|| {
                    let old = args.data.prop("name").cloned();
                    args.data.assign("name", "new");
                    Some(Value::from(format!(
                        "{} was {}",
                        old.to_text(),
                        args.data.prop("name").to_text()
                    )))
                }),
            )
            .with("now", args.data.prop("items").prop(0)),
    )
}

pub fn before_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut calls = lock_calls();
    let is_paid = match args.data.prop("vat").cloned() {
        value if value.is_truthy() => call(&mut calls, Some(&Value::from("paid"))),
        value => value,
    };
    let name = match args.data.prop("name").cloned() {
        value if value.is_truthy() => value,
        _ => call(&mut calls, Some(&Value::from("name"))),
    };
    let missing = match args.data.prop("missing").cloned() {
        value if !value.is_nullish() => value,
        _ => call(&mut calls, Some(&Value::from("missing"))),
    };
    let left = if args.data.prop("vat").is_truthy() {
        Some(Value::Null)
    } else {
        args.data.take_first_at(&["tags"])
    };
    let last = match args.data.prop("vat").cloned() {
        value if value.is_truthy() => args.data.take_last_at(&["tags"]),
        value => value,
    };
    Some(
        Document::new()
            .with("called", called(&mut calls))
            .with("isPaid", is_paid.defined_or(Value::Null))
            .with("last", last.defined_or(Value::Null))
            .with("left", &left)
            .with("missing", &missing)
            .with("name", &name)
            .with("tags", args.data.prop("tags")),
    )
}

pub fn before_before_change_8(args: BeforeChangeArgs) -> Option<Document> {
    let mut known = lock_known();
    let numbers = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| number_of(&mut known, item.prop("name")))
            .collect::<Value>()
    });
    let source = known.clone();
    for item in known.entries().each().iter() {
        if item.prop(1).to_number() > 0.0 {
            known.delete(item.prop(0));
        }
    }
    let left = known.keys();
    known.clear();
    Some(
        Document::new()
            .with("left", &left)
            .with("numbers", &numbers)
            .with("size", source.len()),
    )
}

pub fn before_before_change_9(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut all: Option<Value> = Some(json!([args.data.prop("name").cloned()]));
    args.data.assign("name", "x");
    all.append(args.data.prop("name"));
    let total = run(|| {
        let mut sum: Option<Value> = Some(json!(0));
        for item in args.data.prop("items").list().into_iter().flatten() {
            sum = run(|| Some(add(&sum, item.prop("price"))));
        }
        sum
    });
    args.data
        .append_at(&["items"], json!({ "name": "new", "price": 10 }));
    Some(
        Document::new()
            .with("all", &all)
            .with(
                "now",
                run(|| {
                    let mut sum_2: Option<Value> = Some(json!(0));
                    for item_2 in args.data.prop("items").list().into_iter().flatten() {
                        sum_2 = run(|| Some(add(&sum_2, item_2.prop("price"))));
                    }
                    sum_2
                }),
            )
            .with("total", &total),
    )
}

pub fn before_before_change_10(mut args: BeforeChangeArgs) -> Option<Document> {
    let had = args.data.prop("tags").includes("b");
    let joined = args.data.prop("tags").join(",");
    let value = args.data.prop("tags").list().map(|items| {
        items
            .iter()
            .filter(|tag| !tag.is("b"))
            .cloned()
            .collect::<Value>()
    });
    args.data.assign("tags", value);
    if !had {
        args.data.append_at(&["tags"], "b");
    }
    let text = format!(
        "{}-{}",
        args.data.prop("name").to_text(),
        args.data.prop("vat").to_text()
    );
    args.data.assign("name", &text);
    Some(
        Document::new()
            .with("had", had)
            .with("joined", &joined)
            .with("name", args.data.prop("name"))
            .with("tags", args.data.prop("tags"))
            .with("text", &text),
    )
}
