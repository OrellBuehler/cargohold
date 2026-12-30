use cargohold::{
    BeforeChangeArgs, Document, Value,
    js::{
        Assign, Js, Prop, Query, add, from_entries, hmac_sha256, hypot, join_lists, letters_of,
        search_params, sha256_hex, sha512, sign, stringify, stringify_with, sum_of, text_of,
        to_int32,
    },
    json,
};

pub fn codes_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = sha256_hex(args.data.prop("name"));
    args.data.assign("hash", value);
    let value = text_of(
        &sha512(format!(
            "{}-{}",
            args.data.prop("name").to_text(),
            args.data.prop("vat").to_text()
        )),
        "base64",
    )
    .slice(0, 12);
    args.data.assign("short", value);
    let value = text_of(
        &hmac_sha256("secret", stringify(args.data.prop("items"))),
        "base64url",
    );
    args.data.assign("signature", value);
    Some(args.data)
}

pub fn codes_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = stringify_with(args.data.prop("items"), 2);
    args.data.assign("text", value);
    let value = stringify_with(
        Document::new()
            .with("name", args.data.prop("name"))
            .with("tags", args.data.prop("tags"))
            .with("empty", json!([]))
            .with("none", json!({})),
        "\t",
    );
    args.data.assign("tabs", value);
    Some(args.data)
}

pub fn codes_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = add(
        args.data.prop("name").char_code_at(0),
        args.data.prop("name").length(),
    );
    args.data.assign("code", value);
    let value = letters_of([args.data.prop("name").char_code_at(0) + 1.0, 66.0]);
    args.data.assign("next", value);
    let value = args.data.prop("name").code_point_at(1);
    args.data.assign("point", value);
    let value = format!(
        "[{}|{}]",
        format!("  {} ", args.data.prop("name").to_text())
            .trimmed_start()
            .to_text(),
        format!("  {} ", args.data.prop("name").to_text())
            .trimmed_end()
            .to_text()
    );
    args.data.assign("trimmed", value);
    Some(args.data)
}

pub fn codes_before_change_4(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut hash: Option<Value> = Some(json!(0));
    for i in 0..args.data.prop("name").length().to_number().ceil() as i64 {
        hash = ((f64::from(to_int32(&hash).wrapping_shl(5)) - hash.to_number())
            + args.data.prop("name").char_code_at(i))
        .to_json();
        hash = f64::from(to_int32(&hash)).to_json();
    }
    args.data.assign(
        "color",
        format!(
            "hsl({}, 70%, 50%)",
            (hash.to_number().abs() % 360.0).to_text()
        ),
    );
    Some(args.data)
}

pub fn codes_before_change_5(mut args: BeforeChangeArgs) -> Option<Document> {
    let source = args.data.prop("items").prop(0).cloned();
    args.data.assign(
        "distance",
        ((hypot([
            source.prop("price").to_number(),
            source.prop("quantity").to_number(),
        ]) * 1000.0)
            + 0.5)
            .floor()
            / 1000.0,
    );
    args.data.assign(
        "angle",
        sign(source.prop("quantity").to_number() - 2.0)
            * f64::powf(source.prop("price").to_number(), 2.0),
    );
    args.data.assign(
        "size",
        sum_of(source.prop("quantity"), 5).log2().floor()
            + (source.prop("price").to_number() * std::f64::consts::PI).trunc(),
    );
    Some(args.data)
}

pub fn codes_before_change_6(mut args: BeforeChangeArgs) -> Option<Document> {
    let mut query = search_params(
        Document::new()
            .with("name", args.data.prop("name"))
            .with("page", "2"),
    );
    query.append_param("tag", "a b");
    query.append_param("tag", "ü");
    args.data.assign("query", query.to_string());
    args.data.assign("tags", query.all("tag"));
    args.data.assign("all", from_entries(query.entries()));
    args.data
        .assign("hasPage", query.query_param("page").is_some());
    Some(args.data)
}

pub fn codes_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = args.data.prop("name").slice(2, None::<Value>);
    args.data.assign("rest", value);
    let value = args.data.prop("name").pad_end(2.0 + 20.0, ".");
    args.data.assign("padded", value);
    args.data.assign("size", 6);
    args.data.assign(
        "letters",
        join_lists([
            Some(json!(["Tr".at(0), "Tr".at(-1)])),
            Some(Value::from("Tr")),
        ]),
    );
    Some(args.data)
}
