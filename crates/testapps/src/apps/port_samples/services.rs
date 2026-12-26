use cargohold::{
    BeforeChangeArgs, Document, Error, Result, Value,
    js::{Assign, Js, Prop, add, join_lists, run, sum_of, to_fixed},
    json,
};

use crate::apps::port_samples::greetings;

fn prices_net(item: Option<&Value>) -> Option<Value> {
    (item.prop("price").defined_or(0).to_number() * item.prop("quantity").defined_or(1).to_number())
        .to_json()
}

fn prices_gross(item: Option<&Value>, vat: Option<&Value>) -> Option<Value> {
    let net = prices_net(item);
    ((((net.to_number() * sum_of(1, vat)) * 100.0) + 0.5).floor() / 100.0).to_json()
}

fn shapes_b(name: Option<&Value>, quantity: Option<&Value>) -> Option<Value> {
    if !quantity.is_truthy() {
        return Some(Value::from(format!("no {}", name.to_text())));
    }
    Some(Value::from(format!(
        "{} {}",
        quantity.to_text(),
        name.to_text()
    )))
}

fn labels_of(item: Option<&Value>) -> Option<Value> {
    let others = join_lists([
        Some(json!([item.prop("name").cloned()])),
        Some(json!([item.prop("price").cloned()])),
    ]);
    others
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|item_2| item_2.is_truthy())
                .cloned()
                .collect::<Value>()
        })
        .join(" / ")
        .to_json()
}

pub fn services_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let choice = if args.data.prop("name").is("x") {
        "texts.en"
    } else {
        "texts.de"
    };
    args.data.assign(
        "subject",
        match choice {
            "texts.en" => "Welcome",
            _ => "Willkommen",
        },
    );
    let value = match choice {
        "texts.en" => Some(Value::from(format!(
            "Hi {}!",
            args.data.prop("name").to_text()
        ))),
        _ => Some(Value::from(format!(
            "Hallo {}!",
            args.data.prop("name").to_text()
        ))),
    };
    args.data.assign("text", value);
    args.data.assign("other", "Hi you!");
    args.data.assign("color", "red");
    args.data.assign("sizes", 2);
    Some(args.data)
}

pub fn services_before_change_2(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let locale = if args.data.prop("name").is("x") {
        "en"
    } else {
        "de"
    };
    args.data.assign(
        "subject",
        json!({ "de": "Willkommen", "en": "Welcome" })
            .prop(locale)
            .cloned(),
    );
    let value = match locale {
        "de" => Some(Value::from(format!(
            "Hallo {}!",
            args.data.prop("name").to_text()
        ))),
        "en" => Some(Value::from(format!(
            "Hi {}!",
            args.data.prop("name").to_text()
        ))),
        _ => return Err(Error::internal("text is not a function")),
    };
    args.data.assign("text", value);
    let value = (match locale {
        "de" => Some(Value::from(format!(
            "Hallo {}!",
            args.data.prop("name").to_text()
        ))),
        "en" => Some(Value::from(format!(
            "Hi {}!",
            args.data.prop("name").to_text()
        ))),
        _ => return Err(Error::internal("texts[locale].text is not a function")),
    })
    .slice(0, 4);
    args.data.assign("short", value);
    Ok(Some(args.data))
}

pub fn services_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = {
        let mut items = Vec::new();
        for item in args.data.prop("items").list().into_iter().flatten() {
            items.push(Value::from(format!(
                "{}: {}",
                (match &*item.prop("name").key() {
                    "a" => "A",
                    "b" => "Bee",
                    "other" => "Other",
                    _ => "Other",
                }),
                (match &*item.prop("name").key() {
                    "a" => Some(Value::from(format!(
                        "Good day {}",
                        item.prop("name").to_text()
                    ))),
                    "b" => item.prop("name").repeated(2).to_json(),
                    "other" => Some(Value::from("-")),
                    _ => Some(Value::from("-")),
                })
                .to_text()
            )));
        }
        Value::Array(items)
    };
    args.data.assign("lines", value);
    let value = add(
        (match &*args.data.prop("items").prop(0).prop("name").key() {
            "a" => "A",
            "b" => "Bee",
            "other" => "Other",
            _ => "Other",
        })
        .length(),
        json!({ "a": [1], "b": [] })
            .prop(&args.data.prop("items").prop(0).prop("name").key())
            .cloned()
            .length()
            .defined_or(0),
    );
    args.data.assign("main", value);
    Some(args.data)
}

pub fn services_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                Some(Value::from(
                    Document::new()
                        .with_all(item)
                        .with(
                            "gross",
                            prices_gross(
                                Some(item),
                                args.data.prop("vat").defined_or(0.077).as_ref(),
                            ),
                        )
                        .with(
                            "label",
                            format!("CHF {}", to_fixed(prices_net(Some(item)).to_number(), 2)),
                        ),
                ))
            })
            .collect::<Value>()
    });
    args.data.assign("items", value);
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| prices_net(Some(item)))
            .collect::<Value>()
    });
    args.data.assign("nets", value);
    Some(args.data)
}

pub fn services_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                (match &*item.prop("name").key() {
                    "a" => (item.prop("price").to_number() * 2.0).to_json(),
                    "b" => shapes_b(item.prop("name"), item.prop("quantity")),
                    "x" => Some(Value::Null),
                    _ => None,
                })
                .defined_or("none")
            })
            .collect::<Value>()
    });
    args.data.assign("shapes", value);
    Some(args.data)
}

pub fn services_before_change_6(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let kind = if args.data.prop("items").length().to_number() > 2.0 {
        "long"
    } else {
        "short"
    };
    Ok((match kind {
        "long" => run(|| {
            args.data.assign("kind", "long");
            Some(Value::from(
                args.data
                    .clone()
                    .with("count", args.data.prop("items").length()),
            ))
        }),
        "short" => run(|| {
            args.data.assign("kind", "short");
            Some(Value::from(args.data))
        }),
        _ => return Err(Error::internal("steps[kind] is not a function")),
    })
    .object())
}

pub fn services_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| labels_of(Some(item)))
            .collect::<Value>()
    });
    args.data.assign("labels", value);
    let value = run(|| {
        let others = join_lists([
            Some(json!(["a"])),
            Some(json!([args.data.prop("name").cloned()])),
            Some(json!(["b"])),
        ]);
        others
            .list()
            .map(|items| {
                items
                    .iter()
                    .filter(|item| item.is_truthy())
                    .cloned()
                    .collect::<Value>()
            })
            .join(" / ")
            .to_json()
    });
    args.data.assign("joined", value);
    Some(args.data)
}

pub fn services_before_change_8(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                to_fixed(item.prop("price").to_number() * 0.081, 2)
                    .to_number()
                    .to_json()
            })
            .collect::<Value>()
    });
    args.data.assign("taxes", value);
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                json!({ "a": "reduced" })
                    .prop(&item.prop("name").to_text())
                    .cloned()
                    .defined_or("normal")
            })
            .collect::<Value>()
    });
    args.data.assign("names", value);
    args.data.assign("rate", 0.081);
    Some(args.data)
}

pub fn services_before_change_9(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = format!("Good day {}", args.data.prop("name").to_text());
    args.data.assign("greeting", value);
    let value = run(|| {
        let parts = args.data.prop("name").split(" ").list().map(|items| {
            items
                .iter()
                .filter(|item| item.is_truthy())
                .cloned()
                .collect::<Value>()
        });
        parts
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|part| part.prop(0).upper_case().to_json())
                    .collect::<Value>()
            })
            .join(".")
            .to_json()
    });
    args.data.assign("initials", value);
    let value = args.data.prop("name").truthy_or("nobody");
    args.data.assign("fallback", value);
    let value = args.data.prop("items").length().to_number() >= 3.0;
    args.data.assign("isMany", value);
    greetings::later(&args.data).object()
}
