use cargohold::{
    BeforeChangeArgs, Document, Value, document,
    js::{
        Append, Assign, Js, Map, Prop, Take, add, entries, entries_mut, join_lists, objects_mut,
        values_mut,
    },
    json,
};

pub fn stored_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let meta = Document::new();
    args.data.assign("meta", &meta);
    let value = args.data.prop("name").cloned();
    args.data.assign_at(&["meta", "title"], value);
    let mut rows: Option<Value> = Some(json!([]));
    for item in args.data.prop("items").each().iter() {
        let row = Document::new().with("name", item.prop("name"));
        let row_at = rows.length().unwrap_or_default();
        rows.append(Document::new().with("row", &row).with("at", rows.length()));
        rows.assign_at(
            &[&row_at.to_string(), "row", "sum"],
            item.prop("price").to_number() * item.prop("quantity").defined_or(1).to_number(),
        );
        if rows
            .prop(&row_at.to_string())
            .prop("row")
            .prop("name")
            .is("b")
        {
            rows.assign_at(&[&row_at.to_string(), "row", "isB"], true);
        }
    }
    args.data.assign("rows", &rows);
    Some(args.data)
}

pub fn stored_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut groups = Document::new();
    for item in args.data.prop("items").each().iter() {
        let value = groups
            .prop(&item.prop("name").to_text())
            .defined_or(json!({ "count": 0, "names": [] }));
        groups.assign(&item.prop("name").to_text(), value);
        let value = add(
            groups.prop(&item.prop("name").to_text()).prop("count"),
            item.prop("quantity").defined_or(1),
        );
        groups.assign_at(&[&item.prop("name").to_text(), "count"], value);
        groups.append_all_at(
            &[&item.prop("name").to_text(), "names"],
            item.prop("names").defined_or(json!([])),
        );
    }
    for group in values_mut(&mut groups) {
        let value = group.prop("count").to_number() / args.data.prop("items").length().to_number();
        group.assign("share", value);
        let value = group.prop("last").defined_or(json!({ "at": 0 }));
        group.assign("last", value);
        let value = add(group.prop("last").prop("at"), 1);
        group.assign_at(&["last", "at"], value);
    }
    for (key_2, group_2) in entries_mut(&mut groups) {
        if !group_2.prop("names").length().is_truthy() {
            continue;
        }
        let value = format!("{}:{}", key_2, group_2.prop("names").length().to_text());
        group_2.assign("key", value);
    }
    for (group_3, index_4) in values_mut(&mut groups).zip(0i64..) {
        group_3.append_at(&["names"], index_4.to_string());
        group_3.rearrange_at(&["names"], |list| list.sorted_as_texts());
    }
    args.data.assign("groups", &groups);
    Some(args.data)
}

pub fn stored_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut names = document! { "10": [], "9": [] };
    for tag in args.data.prop("tags").each().iter() {
        let value = names
            .prop(&tag.trimmed().lower_case().to_text())
            .truthy_or(json!([]));
        names.assign(&tag.trimmed().lower_case().to_text(), value);
        names.append_at(&[&tag.trimmed().lower_case().to_text()], tag);
    }
    for list in values_mut(&mut names) {
        list.rearrange(|list_2| list_2.reversed());
    }
    for (name, list_2) in entries_mut(&mut names) {
        list_2.append(&name);
    }
    for ((name_2, list_3), at) in entries_mut(&mut names).zip(0i64..) {
        list_3.splice(0, 0, json!([format!("{}{}", at, name_2)]));
        if list_3.length().to_number() > 3.0 {
            list_3.take_last();
        }
    }
    args.data.assign("names", entries(&names));
    Some(args.data)
}

pub fn stored_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut seen = Map::default();
    for item in args.data.prop("items").each().iter() {
        if seen.get(item.prop("name")).is_truthy() {
            let value = add(seen.get(item.prop("name")).prop("count"), 1);
            seen.get_mut(item.prop("name")).assign("count", value);
        } else {
            seen.set(item.prop("name"), json!({ "count": 1, "names": [] }));
        }
    }
    for group in seen.values_mut() {
        let value = group.prop("count").to_number() * 2.0;
        group.assign("count", value);
    }
    for (key_2, group_2) in seen.entries_mut() {
        group_2.assign("key", key_2);
    }
    for (key_3, group_3) in seen.entries_mut() {
        group_3.append_at(&["names"], key_3);
    }
    for group_4 in seen.values_mut() {
        if group_4.prop("count").to_number() > 2.0 {
            group_4.assign("share", 1);
        }
    }
    args.data.assign("seen", seen.entries());
    Some(args.data)
}

pub fn stored_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    for item in objects_mut(args.data.place_at(&["items"])) {
        if !item.prop("price").to_number().is_above(1.0) {
            continue;
        }
        let value = (((item.prop("price").to_number() * 1.1) * 100.0) + 0.5).floor() / 100.0;
        item.assign("price", value);
    }
    for item_2 in objects_mut(args.data.place_at(&["items"])) {
        if !item_2.prop("names").is_truthy() {
            continue;
        }
        if !item_2.prop("names").length().is_truthy() {
            continue;
        }
        let value = item_2.prop("names").prop(0).cloned();
        item_2.assign("first", value);
    }
    let mut rows: Option<Value> = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item_3| Some(json!([item_3.prop("price").cloned(), 1])))
            .collect::<Value>()
    });
    for row in values_mut(&mut rows) {
        row.append(9);
        row.rearrange(|list| list.sorted_as_texts());
    }
    for row_2 in values_mut(&mut rows) {
        row_2.rearrange(|list| list.reversed());
    }
    args.data.assign("sorted", &rows);
    Some(args.data)
}

pub fn stored_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut report = document! { "missing": [], "names": [] };
    for item in args.data.prop("items").each().iter() {
        if item.prop("price").is_undefined() {
            report.append_at(&["missing"], item.prop("name"));
        } else {
            report.append_at(&["names"], item.prop("name"));
        }
        if item.prop("price").to_number() > 2.0 {
            report.assign("most", item.prop("name"));
        }
    }
    report.append_at(&["missing"], "end");
    args.data.assign("report", &report);
    args.data.assign(
        "all",
        join_lists([
            report.prop("missing").cloned(),
            report.prop("names").cloned(),
        ]),
    );
    Some(args.data)
}

pub fn stored_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut own = document! { "more": { "names": [] }, "count": 0 };
    let seen = Document::new();
    let mut options = Document::new().with("least", 1).with("seen", &seen);
    let mut changed: Option<Value> = Some(Value::from(false));
    for item in args.data.prop("items").each().iter() {
        if options
            .prop("seen")
            .prop(&item.prop("name").to_text())
            .defined_or(0)
            .is_at_least(options.prop("least"))
        {
            continue;
        }
        let value = add(
            options
                .prop("seen")
                .prop(&item.prop("name").to_text())
                .defined_or(0),
            1,
        );
        options.assign_at(&["seen", &item.prop("name").to_text()], value);
        changed = Some(Value::from(true));
        own.append_at(&["more", "names"], item.prop("name"));
        let value = add(own.prop("count"), 1);
        own.assign("count", value);
    }
    if changed.is_truthy() {
        args.data.assign(
            "seen",
            json!([own.to_json(), options.prop("seen").cloned()]),
        );
    }
    Some(args.data)
}
