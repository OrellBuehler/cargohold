use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{Append, Assign, Js, Prop, add, join_lists, pattern, run, to_fixed},
    json,
};

fn escape(value: Option<&Value>) -> String {
    if value.is_null() || value.is_undefined() {
        return "".into();
    }
    let text = value.to_text();
    if pattern!(r#"[",\n]"#).test(&text) {
        format!(
            "\"{}\"",
            text.replaced(pattern!(r#"""#, "g"), "\"\"").to_text()
        )
    } else {
        text.to_string()
    }
}

fn problems_of(data: &Document) -> Option<Value> {
    let mut problems: Option<Value> = Some(json!([]));
    'each: {
        if data.prop("items").length().is_truthy() {
            break 'each;
        }
        problems.append("empty");
    }
    'each: {
        if data.prop("name").is_truthy() {
            break 'each;
        }
        problems.append("nameless");
    }
    'each: {
        if !data.prop("items").list().is_some_and(|items| {
            items
                .iter()
                .any(|item| item.prop("price").to_number() > 10.0)
        }) {
            break 'each;
        }
        problems.append("warning: expensive");
    }
    problems
}

pub fn lists_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = run(|| -> String {
        let header = json!([
            escape(Some(&Value::from("ID"))),
            escape(Some(&Value::from("Name, first"))),
            escape(Some(&Value::from("Price"))),
            escape(Some(&Value::from("Note")))
        ])
        .join(",");
        let lines = args.data.prop("items").list().map(|items| {
            items
                .iter()
                .map(|row| {
                    json!([
                        escape(row.prop("id")),
                        escape(row.prop("name").to_text().upper_case().to_json().as_ref()),
                        escape(Some(&Value::from(format!(
                            "CHF {}",
                            to_fixed(row.prop("price").to_number(), 2)
                        )))),
                        escape(row.prop("note"))
                    ])
                    .join(",")
                    .to_json()
                })
                .collect::<Value>()
        });
        join_lists([Some(json!([header.to_json()])), lines.clone()])
            .join("\n")
            .to_text()
    });
    args.data.assign("csv", value);
    Some(args.data)
}

pub fn lists_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = run(|| -> String {
        let header = json!([
            escape(Some(&Value::from("Name"))),
            escape(Some(&Value::from("Price")))
        ])
        .join(",");
        let lines = args.data.prop("items").list().map(|items| {
            items
                .iter()
                .map(|row| {
                    json!([
                        escape(row.prop("name")),
                        escape(Some(&Value::from(format!(
                            "CHF {}",
                            to_fixed(row.prop("price").to_number(), 2)
                        ))))
                    ])
                    .join(",")
                    .to_json()
                })
                .collect::<Value>()
        });
        join_lists([Some(json!([header.to_json()])), lines.clone()])
            .join("\n")
            .to_text()
    });
    args.data.assign("csv", value);
    Some(args.data)
}

pub fn lists_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = run(|| -> String {
        let header = json!([
            escape(Some(&Value::from("Name"))),
            escape(Some(&Value::from("Price"))),
            escape(Some(&Value::from("Quantity")))
        ])
        .join(",");
        let lines = args.data.prop("items").list().map(|items| {
            items
                .iter()
                .map(|row| {
                    json!([
                        escape(row.prop("name")),
                        escape(Some(&Value::from(format!(
                            "CHF {}",
                            to_fixed(row.prop("price").to_number(), 2)
                        )))),
                        escape(row.prop("quantity"))
                    ])
                    .join(",")
                    .to_json()
                })
                .collect::<Value>()
        });
        join_lists([Some(json!([header.to_json()])), lines.clone()])
            .join("\n")
            .to_text()
    });
    args.data.assign("csv", value);
    Some(args.data)
}

pub fn lists_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = run(|| {
        let text = format!("  {} And More ", args.data.prop("name").to_text());
        run(|| {
            let mut value: Option<Value> = Some(Value::from(text.clone()));
            value = run(|| value.trimmed().to_json());
            value = run(|| value.lower_case().to_json());
            value = run(|| value.replaced(pattern!(r"\s+", "g"), "-").to_json());
            value
        })
    });
    args.data.assign("slug", value);
    args.data.assign(
        "other",
        run(|| {
            let mut value: Option<Value> = Some(Value::from(" A b "));
            value = run(|| value.trimmed().to_json());
            value = run(|| value.lower_case().to_json());
            value
        }),
    );
    Some(args.data)
}

pub fn lists_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = problems_of(&args.data);
    args.data.assign("problems", value);
    let value = !args.data.prop("items").length().is_truthy()
        || !args.data.prop("name").is_truthy()
        || args.data.prop("items").list().is_some_and(|items| {
            items
                .iter()
                .any(|item| item.prop("price").to_number() > 10.0)
        });
    args.data.assign("isBad", value);
    let value = args.data.prop("items").length().is_truthy() && args.data.prop("name").is_truthy();
    args.data.assign("isFine", value);
    Some(args.data)
}

pub fn lists_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut result: Option<Value> = args.data.prop("items").length().to_json();
    result = Some(add(&result, 1));
    result = (result.to_number() * 2.0).to_json();
    result = (result.to_number() - args.data.prop("items").length().to_number()).to_json();
    args.data.assign("result", &result);
    Some(args.data)
}

pub fn lists_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    args.data.assign("empty", "0: No items");
    args.data.assign("nameless", "1: No name");
    Some(args.data)
}

pub fn lists_before_change_8(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").length();
    args.data.assign("count", value);
    let value = run(|| {
        let mut sum: Option<Value> = Some(json!(0));
        for item in args.data.prop("items").list().into_iter().flatten() {
            sum = run(|| Some(add(&sum, item.prop("quantity").defined_or(0))));
        }
        sum
    });
    args.data.assign("quantity", value);
    Some(args.data)
}

pub fn lists_before_change_9(mut args: BeforeChangeArgs) -> Option<Document> {
    {
        {
            let value = args.data.prop("name").trimmed();
            args.data.assign("name", value);
        }
        args.data.assign("isApplied", true);
    }
    {
        {
            let value = args.data.prop("items").prop(0).prop("name").cloned();
            args.data.assign("first", value);
        }
        args.data.assign("isApplied", true);
        {
            let value = args.data.prop("items").at(-1).prop("name").cloned();
            args.data.assign("last", value);
        }
    }
    Some(args.data)
}

pub fn lists_before_change_10(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = format!(
        "<b>Items: {}</b>",
        args.data.prop("items").length().to_text()
    );
    args.data.assign("html", value);
    Some(args.data)
}
