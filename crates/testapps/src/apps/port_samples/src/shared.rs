use std::sync::LazyLock;

use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{Assign, Js, Prop, Take, entries, join_lists, keys, values},
    json,
};

use crate::apps::port_samples::src::constants;

fn labels() -> &'static Value {
    static LABELS: LazyLock<Value> = LazyLock::new(|| {
        json!({
            "a": "First",
            "b": "Second",
            "deep": { "list": [1, 2] },
            "none": null,
        })
    });
    &LABELS
}

fn allowed() -> &'static Value {
    static ALLOWED: LazyLock<Value> = LazyLock::new(|| json!({ "a": true, "b": false }));
    &ALLOWED
}

fn allowed_2() -> &'static Value {
    static ALLOWED_2: LazyLock<Value> = LazyLock::new(|| json!({ "a": false, "é": true }));
    &ALLOWED_2
}

pub fn shared_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                allowed()
                    .prop(&item.prop("name").to_text())
                    .defined_or("unknown")
            })
            .collect::<Value>()
    });
    args.data.assign("allowed", value);
    Some(args.data)
}

pub fn shared_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                allowed_2()
                    .prop(&item.prop("name").to_text())
                    .defined_or("unknown")
            })
            .collect::<Value>()
    });
    args.data.assign("allowed", value);
    Some(args.data)
}

pub fn shared_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = ["a", "b"]
        .iter()
        .any(|item| args.data.prop("items").prop(0).prop("name").is(item));
    args.data.assign("isKnown", value);
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| json!(["a", "b"]).index_of(item.prop("name")).to_json())
            .collect::<Value>()
    });
    args.data.assign("places", value);
    args.data.assign(
        "upper",
        json!(["a", "b"]).list().map(|items| {
            items
                .iter()
                .map(|state| state.upper_case().to_json())
                .collect::<Value>()
        }),
    );
    args.data.assign(
        "all",
        join_lists([Some(json!(["a", "b"])), Some(json!(["c"]))]),
    );
    for state in json!(["a", "b"]).list().into_iter().flatten() {
        args.data.assign(&state.to_text(), 1);
    }
    if !(args.data.prop("name").is("a") || args.data.prop("name").is("b")) {
        args.data.assign("state", "a");
    }
    Some(args.data)
}

pub fn shared_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                labels()
                    .prop(&item.prop("name").to_text())
                    .defined_or("none")
            })
            .collect::<Value>()
    });
    args.data.assign("labels", value);
    args.data.assign("first", "First");
    args.data.assign("none", Value::Null);
    args.data
        .assign("copy", Document::new().with_all(labels()).with("c", 1));
    args.data.assign("keys", keys(labels()));
    args.data.assign(
        "pairs",
        entries(labels().prop("deep")).list().map(|items| {
            items
                .iter()
                .map(|item| {
                    Some(Value::from(format!(
                        "{}: {}",
                        item.prop(0).to_text(),
                        item.prop(1).to_text()
                    )))
                })
                .collect::<Value>()
        }),
    );
    args.data
        .assign("second", labels().prop("deep").prop("list").prop(1));
    Some(args.data)
}

pub fn shared_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                constants::colors()
                    .prop(&item.prop("name").to_text())
                    .prop("hex")
                    .cloned()
            })
            .collect::<Value>()
    });
    args.data.assign("colors", value);
    args.data.assign(
        "names",
        constants::colors().prop("a").prop("names").join(", "),
    );
    let value = args.data.prop("items").list().is_some_and(|items| {
        items
            .iter()
            .all(|item| constants::colors().has(&item.prop("name").to_text()))
    });
    args.data.assign("areColors", value);
    let value = values(constants::size()).list().map(|items| {
        items
            .iter()
            .filter(|size| !size.is(args.data.prop("items").prop(0).prop("name")))
            .cloned()
            .collect::<Value>()
    });
    args.data.assign("sizes", value);
    let value = args.data.prop("items").prop(0).prop("name").is("b");
    args.data.assign("isLarge", value);
    Some(args.data)
}

pub fn shared_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.rearrange_at(&["items"], |list| {
        list.sorted(|a, b| {
            constants::order()
                .prop(&a.prop("name").to_text())
                .defined_or(9)
                .to_number()
                - constants::order()
                    .prop(&b.prop("name").to_text())
                    .defined_or(9)
                    .to_number()
        })
    });
    let value = constants::rows()
        .list()
        .and_then(|items| {
            items.iter().find(|item| {
                item.prop("id")
                    .is(args.data.prop("items").prop(0).prop("id"))
            })
        })
        .prop("label")
        .cloned();
    args.data.assign("row", value);
    args.data.assign("rows", constants::rows().slice(0, 3));
    args.data.assign("count", 50);
    Some(args.data)
}
