use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{Append, Assign, Js, Prop, Take, add, join_lists, smallest, values},
    json,
};

fn wrap(words: Option<&Value>, most: Option<&Value>) -> Option<Value> {
    let mut lines: Option<Value> = Some(json!([]));
    for word in words.each().iter() {
        let last_at = (lines.length().to_number() - 1.0).to_text();
        if lines.prop(&last_at).is_truthy()
            && add(lines.prop(&last_at).prop("width"), word.length()).is_below(most)
        {
            let value = add(
                lines.prop(&last_at).prop("text"),
                format!(" {}", word.to_text()),
            );
            lines.assign_at(&[&last_at, "text"], value);
            let value = add(lines.prop(&last_at).prop("width"), add(word.length(), 1));
            lines.assign_at(&[&last_at, "width"], value);
        } else {
            lines.append(
                Document::new()
                    .with("text", word)
                    .with("width", word.length()),
            );
        }
    }
    lines
}

fn pages(items: Option<&Value>, size: Option<&Value>) -> Option<Value> {
    let mut all: Option<Value> = Some(json!([{ "items": [], "full": false }]));
    for item in items.each().iter() {
        if all.at(-1).prop("items").length().is_at_least(size) {
            all.assign_at(
                &[&(all.length().to_number() - 1.0).to_string(), "full"],
                true,
            );
            all.append(json!({ "items": [], "full": false }));
        }
        all.append_at(
            &[&(all.length().to_number() - 1.0).to_string(), "items"],
            item.prop("name"),
        );
    }
    all
}

pub fn growing_before_change(args: BeforeChangeArgs) -> Option<Document> {
    let mut groups: Option<Value> = Some(json!([]));
    let mut current_at = String::new();
    for item in args.data.prop("items").each().iter() {
        if !groups.prop(&current_at).is_truthy()
            || !groups.prop(&current_at).prop("name").is(item.prop("name"))
        {
            groups.append(
                Document::new()
                    .with("name", item.prop("name"))
                    .with("ids", json!([])),
            );
            current_at = (groups.length().to_number() - 1.0).to_text();
        }
        groups.append_at(&[&current_at, "ids"], item.prop("id"));
        let value = add(
            groups.prop(&current_at).prop("total").defined_or(0),
            item.prop("price"),
        );
        groups.assign_at(&[&current_at, "total"], value);
    }
    Some(
        Document::new()
            .with("groups", &groups)
            .with("last", groups.prop(&current_at).prop("name")),
    )
}

pub fn growing_before_change_2(args: BeforeChangeArgs) -> Option<Document> {
    let mut groups: Option<Value> = Some(json!([]));
    let mut current_at = String::new();
    for (item, index) in args
        .data
        .prop("items")
        .list()
        .into_iter()
        .flatten()
        .zip(0i64..)
    {
        if ((index as f64) % 2.0).is(0) {
            groups.append(
                Document::new()
                    .with("name", format!("{} {}", item.prop("name").to_text(), index))
                    .with("ids", json!([index])),
            );
            current_at = (groups.length().to_number() - 1.0).to_text();
        } else {
            groups.append_at(&[&current_at, "ids"], item.prop("id"));
            groups.append_all_at(&[&current_at, "ids"], item.prop("names"));
        }
    }
    if groups.prop(&current_at).is_truthy() {
        let value = groups.length();
        groups.assign_at(&[&current_at, "total"], value);
    }
    Some(Document::new().with("groups", &groups))
}

pub fn growing_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "lines",
                wrap(
                    Some(&join_lists([
                        args.data.prop("tags").cloned(),
                        args.data.prop("tags").cloned(),
                        Some(json!([args.data.prop("name").cloned()])),
                    ])),
                    Some(&json!(8)),
                ),
            )
            .with("pages", pages(args.data.prop("items"), Some(&json!(2)))),
    )
}

pub fn growing_before_change_4(args: BeforeChangeArgs) -> Option<Document> {
    let mut queue: Option<Value> = Some(json!([args.data.prop("content").prop("root").cloned()]));
    let mut types: Option<Value> = Some(json!([]));
    let mut at = 0;
    while queue.prop(at).is_some() {
        let node = queue.prop(at).cloned();
        at += 1;
        types.append(node.prop("type"));
        for child in node.prop("children").defined_or(json!([])).each().iter() {
            queue.append(child);
        }
    }
    Some(
        Document::new()
            .with("types", &types)
            .with("size", queue.length()),
    )
}

pub fn growing_before_change_5(args: BeforeChangeArgs) -> Option<Document> {
    let mut list: Option<Value> = Some(join_lists([args.data.prop("tags").cloned()]));
    let mut seen: Option<Value> = Some(json!([]));
    let mut next = 0i64;
    while list.prop(next).is_some() {
        let index = next;
        next += 1;
        let tag = list.prop(index).cloned();
        if list.length().to_number() < 9.0 {
            list.append(format!("{}{}", tag.to_text(), index));
        }
        seen.append(format!("{}:{}", index, tag.to_text()));
    }
    Some(Document::new().with("list", &list).with("seen", &seen))
}

pub fn growing_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut next = 0i64;
    while args.data.prop("items").prop(next).is_some() {
        let at = next;
        next += 1;
        let value = add(
            args.data.prop("items").prop(&at.to_string()).prop("price"),
            1,
        );
        args.data
            .assign_at(&["items", &at.to_string(), "price"], value);
        if args
            .data
            .prop("items")
            .prop(&at.to_string())
            .prop("price")
            .to_number()
            > 10.0
            && args.data.prop("items").length().to_number() < 6.0
        {
            args.data.append_at(
                &["items"],
                Document::new()
                    .with("id", 9)
                    .with(
                        "name",
                        args.data.prop("items").prop(&at.to_string()).prop("name"),
                    )
                    .with("price", 1),
            );
        }
    }
    Some(args.data)
}

pub fn growing_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = smallest([args.data.prop("tags").length().to_number(), 2.0]);
    args.data.assign_at(&["tags", "length"], value);
    let mut rest: Option<Value> = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| item.prop("name").cloned())
            .collect::<Value>()
    });
    let mut all: Option<Value> = Some(json!([]));
    while rest.length().to_number() > 0.0 {
        all.append(rest.splice(0, 2, Value::Null).join("+"));
        if all.length().is(1) {
            all.append("first");
        }
    }
    let own = join_lists([all.clone()]);
    all.assign("length", 0);
    all.append(own.length().to_text());
    args.data
        .assign("names", Document::new().with("all", &all).with("own", &own));
    Some(args.data)
}

pub fn growing_before_change_8(args: BeforeChangeArgs) -> Option<Document> {
    let mut by_name = Document::new();
    let mut groups: Option<Value> = Some(json!([]));
    for item in args.data.prop("items").each().iter() {
        if !by_name.prop(&item.prop("name").to_text()).is_truthy() {
            by_name.assign(
                &item.prop("name").to_text(),
                Document::new()
                    .with("name", item.prop("name"))
                    .with("ids", json!([])),
            );
        }
        by_name.append_at(&[&item.prop("name").to_text(), "ids"], item.prop("id"));
    }
    for group in values(&by_name).each().iter() {
        groups.append(group);
    }
    Some(
        Document::new()
            .with("byName", &by_name)
            .with("groups", &groups),
    )
}
