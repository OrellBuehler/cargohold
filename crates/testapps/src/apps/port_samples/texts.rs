use cargohold::{
    BeforeChangeArgs, Document, Error, Result, Value,
    js::{Append, Assign, Hash, Js, Map, Prop, Set, add, pattern, text_of},
    json,
};

fn forms_x(text: Option<&Value>) -> Option<Value> {
    Some(add(text, text))
}

fn digest_of(parts: Option<&Value>) -> Option<Value> {
    let mut hash = Hash::sha256();
    for part in parts.each().iter() {
        hash.add(part);
    }
    Some(Value::from(text_of(&hash.digest(), "hex")))
}

pub fn texts_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = digest_of(args.data.prop("tags"));
    args.data.assign("digest", value);
    let mut hash = Hash::sha256().update(args.data.prop("name")).update("\n");
    if args.data.prop("tags").length().is_truthy() {
        hash.add(args.data.prop("tags").prop(0));
    }
    args.data
        .assign("short", text_of(&hash.digest(), "base64url").slice(0, 12));
    let mut signed = Hash::hmac_sha256("key");
    signed.add(args.data.prop("name"));
    args.data.assign("signed", text_of(&signed.digest(), "hex"));
    Some(args.data)
}

pub fn texts_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("name").found_at(pattern!(r"\s|x$"));
    args.data.assign("at", value);
    let value = if args.data.prop("at").is(-1) {
        args.data.prop("name").cloned()
    } else {
        args.data.prop("name").slice(0, args.data.prop("at"))
    };
    args.data.assign("head", value);
    let value = args.data.prop("tags").list().map(|items| {
        items
            .iter()
            .map(|tag| tag.found_at(pattern!("[a-z]+", "i")).to_json())
            .collect::<Value>()
    });
    args.data.assign("places", value);
    Some(args.data)
}

pub fn texts_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut names: Option<Value> = Some(json!([]));
    let value_2 = "Dear {name}, {kind} and {vat} for {name}".replaced_with(
        pattern!(r"\{(\w+)\}", "g"),
        |found| {
            names.append(found.group(1));
            let value = args.data.prop(&found.group(1).to_text()).cloned();
            if value.is_undefined() {
                return found.group(0).to_json();
            }
            value.to_text().trimmed().to_json()
        },
    );
    args.data.assign("text", value_2);
    args.data.assign("names", &names);
    let value_2 = args
        .data
        .prop("name")
        .replaced_with(pattern!("l+", "g"), |found| {
            format!(" {} ", found.group(0).to_text())
        });
    args.data.assign("wide", value_2);
    let value_2 = args
        .data
        .prop("name")
        .replaced_with(pattern!(r"(\w)(\w)"), |found| {
            let both = add(found.group(2), found.group(1));
            if both.is(add(found.group(1), found.group(2))) {
                both.to_json()
            } else {
                Some(Value::from(format!("<{}>", both.to_text())))
            }
        });
    args.data.assign("first", value_2);
    args.data
        .assign("kept", "a-b-c".replaced_all_with("-", |_| "$&".to_string()));
    Some(args.data)
}

pub fn texts_before_change_4(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = args.data.prop("tags").list().map(|items| {
        items
            .iter()
            .filter(|tag| !Set::new(json!(["b", "z"])).contains(tag))
            .cloned()
            .collect::<Value>()
    });
    args.data.assign("shown", value);
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .map(|item| {
                Map::new(json!([["a", "First"], ["b", "Second"]]))
                    .get(item.prop("name"))
                    .defined_or(item.prop("name"))
            })
            .collect::<Value>()
    });
    args.data.assign("labels", value);
    let form = if args.data.prop("items").length().to_number() > 1.0 {
        "long"
    } else {
        "loud"
    };
    let value = match form {
        "long" => args.data.prop("name").pad_end(12, ".").to_json(),
        "loud" => args.data.prop("name").upper_case().to_json(),
        "b" => args.data.prop("name").lower_case().to_json(),
        "x" => forms_x(args.data.prop("name")),
        _ => return Err(Error::internal("form is not a function")),
    };
    args.data.assign("formed", value);
    let value = if matches!(&*args.data.prop("name").key(), "long" | "loud" | "b" | "x") {
        match &*args.data.prop("name").key() {
            "long" => "a".pad_end(12, ".").to_json(),
            "loud" => "a".upper_case().to_json(),
            "b" => "a".lower_case().to_json(),
            "x" => forms_x(Some(&Value::from("a"))),
            _ => return Err(Error::internal("named is not a function")),
        }
    } else {
        Some(Value::Null)
    };
    args.data.assign("named", value);
    let value = matches!(
        &*args.data.prop("items").prop(0).prop("name").key(),
        "long" | "loud" | "b" | "x"
    ) || matches!(
        &*args.data.prop("items").prop(0).prop("name").key(),
        "long" | "loud" | "b" | "x"
    ) || matches!(
        &*args.data.prop("items").prop(0).prop("name").key(),
        "long" | "loud" | "b" | "x"
    );
    args.data.assign("hasOther", value);
    Ok(Some(args.data))
}

pub fn texts_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = json!([
        args.data.to_json(),
        args.data.prop("tags").cloned(),
        args.data.prop("name").cloned(),
        args.data.prop("vat").defined_or(1),
        (1.0 > 0.0)
    ])
    .list()
    .map(|items| {
        items
            .iter()
            .map(|value| value.constructor_name().to_json())
            .collect::<Value>()
    });
    args.data.assign("kinds", value);
    let value = json!([
        args.data.to_json(),
        args.data.prop("tags").cloned(),
        args.data.prop("content").cloned()
    ])
    .list()
    .map(|items| {
        items
            .iter()
            .map(|value| Some(Value::from(value.constructor_name().is("Object"))))
            .collect::<Value>()
    });
    args.data.assign("plain", value);
    let value = args.data.prop("content").constructor_name().is("Object");
    args.data.assign("isBare", value);
    Some(args.data)
}

pub fn texts_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    let prefix = format!("{}!", args.data.prop("name").to_text());
    args.data.assign("first", format!("{}-1", prefix));
    let value = args.data.prop("items").list().map(|items| {
        items
            .iter()
            .zip(0i64..)
            .map(|(_, at)| {
                Some(Value::from(format!(
                    "{}-{}",
                    prefix,
                    ((at as f64) + 2.0).to_text()
                )))
            })
            .collect::<Value>()
    });
    args.data.assign("others", value);
    Some(args.data)
}

pub fn texts_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("name").upper_case();
    args.data.assign("large", value);
    args.data.assign("small", "IÄÖ".lower_case());
    let value = format!(
        "{}/{}",
        args.data.prop("name").to_text(),
        args.data.prop("vat").to_text()
    );
    args.data.assign("pair", value);
    let value = "x".repeated(args.data.prop("items").length());
    args.data.assign(
        &format!("own_{}", args.data.prop("items").length().to_text()),
        value,
    );
    let value = args
        .data
        .prop("name")
        .prop(args.data.prop("name").length().to_number() - 1.0)
        .defined_or(Value::Null);
    args.data.assign("letter", value);
    let value = args
        .data
        .prop("items")
        .prop(args.data.prop("items").length().to_number() - 1.0)
        .prop("name")
        .cloned();
    args.data.assign("last", value);
    Some(args.data)
}
