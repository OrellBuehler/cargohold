use cargohold::{
    BeforeChangeArgs, Document, Result, Value,
    js::{
        Assign, Js, Prop, Query, Url, basename, date_parse, decode_uri, decode_uri_component,
        dirname, encode_uri, encode_uri_component, extname, join_paths,
    },
    json,
};

fn parsed(address: Option<&Value>) -> Option<Url> {
    Url::new(address).ok()
}

fn without_2(address: Option<&Value>, names: Option<&Value>) -> Result<Url> {
    let mut url = Url::new(address)?;
    for name in names.each().iter() {
        url.delete_param(name);
    }
    Ok(url)
}

pub fn addresses_before_change(mut args: BeforeChangeArgs) -> Option<Document> {
    let Ok(url) = Url::new(
        args.data
            .prop("name")
            .truthy_or("https://example.com/a?list=1"),
    ) else {
        args.data.assign("problem", "Not an address");
        return Some(args.data);
    };
    args.data.assign("host", url.hostname());
    args.data
        .assign("hasList", url.query_param("list").is_some());
    args.data
        .assign("isFirst", url.params().all("list").includes("1"));
    Some(args.data)
}

pub fn addresses_before_change_2(mut args: BeforeChangeArgs) -> Option<Document> {
    let url = match Url::new(format!("https://{}", args.data.prop("name").to_text())) {
        Ok(url) => url,
        Err(error) => {
            let value = format!(
                "{}: {}",
                error.name,
                args.data.prop("name").length().to_text()
            );
            args.data.assign("problem", value);
            return Some(args.data);
        }
    };
    args.data.assign("host", url.host());
    Some(args.data)
}

pub fn addresses_before_change_3(mut args: BeforeChangeArgs) -> Option<Document> {
    let url = parsed(
        (if args.data.prop("name").is_truthy() {
            args.data.prop("name").cloned()
        } else {
            Some(Value::from(format!(
                "http://localhost:3000/{}#end",
                args.data.prop("tags").length().to_text()
            )))
        })
        .as_ref(),
    );
    let Some(url) = url else {
        args.data.assign("problem", "Not an address");
        return Some(args.data);
    };
    args.data.assign("port", url.port());
    args.data.assign("end", url.hash());
    args.data.assign(
        "isOwn",
        url.hostname() == "example.com" && url.query_param("v").is_some(),
    );
    Some(args.data)
}

pub fn addresses_before_change_4(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let url = if args.data.prop("tags").length().to_number() > 2.0 {
        Some(Url::new(format!(
            "https://example.com/?v={}",
            args.data.prop("tags").prop(2).to_text()
        ))?)
    } else {
        None
    };
    args.data.assign("tag", url.params().query_param("v"));
    args.data
        .assign("path", url.as_ref().map(Url::pathname).defined_or("none"));
    args.data.assign(
        "isLong",
        url.is_some() && url.as_ref().map(Url::href).length().to_number() > 25.0,
    );
    Ok(Some(args.data))
}

pub fn addresses_before_change_5(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut last: Option<Url> = None;
    for tag in args.data.prop("tags").each().iter() {
        if Url::is_known(format!("https://{}.example.com", tag.to_text())) {
            last = Some(Url::new(format!(
                "https://{}.example.com/{}",
                tag.to_text(),
                tag.to_text()
            ))?);
        }
    }
    args.data.assign(
        "last",
        if last.is_some() {
            last.as_ref().map(Url::href).to_json()
        } else {
            Some(Value::from("none"))
        },
    );
    args.data
        .assign("lastHost", last.as_ref().map(Url::hostname));
    Ok(Some(args.data))
}

pub fn addresses_before_change_6(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut url = without_2(
        Some(&Value::from(format!(
            "https://example.com/?a=1&b={}&a=2&c",
            args.data.prop("items").length().to_text()
        ))),
        Some(&json!(["a", "c"])),
    )?;
    if !url.query_param("d").is_some() {
        url.set_param("d", args.data.prop("name"));
    }
    args.data.assign("address", url.to_string());
    Ok(Some(args.data))
}

pub fn addresses_before_change_7(mut args: BeforeChangeArgs) -> Option<Document> {
    let value =
        (!args.data.prop("name").is_truthy())
            .is(args.data.prop("items").length().to_number() > 0.0);
    args.data.assign("isEqual", value);
    let value = (!args.data.prop("name").is_truthy()).is(args.data.prop("name"));
    args.data.assign("isText", value);
    Some(args.data)
}

pub fn addresses_before_change_8(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let file = format!(
        "/files/{}/{}.tar.gz",
        args.data.prop("name").to_text(),
        args.data.prop("tags").prop(0).to_text()
    );
    args.data.assign("file", basename(&file, None::<String>)?);
    args.data.assign("stem", basename(&file, extname(&file)?)?);
    args.data.assign("folder", dirname(&file)?);
    let value = join_paths([
        "/files".string(),
        args.data.prop("name").string(),
        "..".string(),
        "./x".string(),
        args.data.prop("tags").prop(0).defined_or("").string(),
    ])?;
    args.data.assign("joined", value);
    Ok(Some(args.data))
}

pub fn addresses_before_change_9(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = basename(args.data.prop("password"), None::<String>)?;
    args.data.assign("name", value);
    Ok(Some(args.data))
}

pub fn addresses_before_change_10(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let encoded = encode_uri_component(format!("{}/%?", args.data.prop("name").to_text()));
    args.data.assign("decoded", decode_uri_component(&encoded)?);
    args.data.assign("partly", decode_uri(&encoded)?);
    let value = encode_uri(format!(
        "https://example.com/{} b?x=%",
        args.data.prop("name").to_text()
    ));
    args.data.assign("whole", value);
    Ok(Some(args.data))
}

pub fn addresses_before_change_11(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let value = decode_uri_component(format!("{}%", args.data.prop("name").to_text()))?;
    args.data.assign("decoded", value);
    Ok(Some(args.data))
}

pub fn addresses_before_change_12(mut args: BeforeChangeArgs) -> Option<Document> {
    let value = date_parse(args.data.prop("start"));
    args.data.assign("at", value);
    let value = date_parse(args.data.prop("password")).is_nan();
    args.data.assign("isMissing", value);
    let value = date_parse(args.data.prop("items").length());
    args.data.assign("year", value);
    let value = args
        .data
        .prop("items")
        .prop(0)
        .prop("price")
        .is_safe_integer();
    args.data.assign("isSafe", value);
    args.data
        .assign("isLarge", f64::powf(2.0, 53.0).is_safe_integer());
    let value = args.data.prop("name").lower_case();
    args.data.assign("lower", value);
    let value = args.data.prop("name").upper_case();
    args.data.assign("upper", value);
    Some(args.data)
}
