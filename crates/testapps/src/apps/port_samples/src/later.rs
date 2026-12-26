use std::sync::LazyLock;

use cargohold::{
    BeforeChangeArgs, Document, Entity, Error, I18n, Result, Value, document,
    js::{
        Append, Assign, Js, Map, Prop, Query, Set, Url, add, field_errors, get_utc_date,
        get_utc_month, in_radix, join_lists, run, set_utc_month, status_code, time_of, to_int32,
    },
    json,
};
use http::StatusCode;

fn minutes() -> &'static Map {
    static MINUTES: LazyLock<Map> = LazyLock::new(|| Map::new(json!([["a", 30], ["b", 90]])));
    &MINUTES
}

fn known() -> &'static Set {
    static KNOWN: LazyLock<Set> = LazyLock::new(|| Set::new(json!(["a", "b", "xyz"])));
    &KNOWN
}

pub fn later_before_change(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "times",
                args.data.prop("items").list().map(|items| {
                    items
                        .iter()
                        .map(|item| minutes().get(item.prop("name")).defined_or(60))
                        .collect::<Value>()
                }),
            )
            .with(
                "known",
                args.data
                    .prop("items")
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .filter(|item| known().contains(item.prop("name")))
                            .cloned()
                            .collect::<Value>()
                    })
                    .length(),
            )
            .with(
                "all",
                join_lists([Some(minutes().keys()), Some(known().values())]),
            )
            .with("size", 1024.0 * (minutes().len() as f64)),
    )
}

pub fn later_before_change_2(args: BeforeChangeArgs) -> Result<Option<Document>> {
    Ok(Some(Document::new().with(
        "count",
        run(|| -> Result<_> {
            if args.data.prop("items").length().to_number() > 2.0 {
                return Err(Error::api(
                    "At most 2",
                    status_code(
                        (if args.data.prop("items").length().to_number() > 4.0 {
                            Some(json!({ "status": 413 }))
                        } else {
                            None
                        })
                        .prop("status")
                        .defined_or(409),
                    )?,
                )
                .with_name("TooMuch"));
            }
            Ok(args.data.prop("items").length().to_json())
        })?,
    )))
}

pub fn later_before_change_3(args: BeforeChangeArgs) -> Option<Document> {
    if let Err(error) = run(|| -> Result<_> {
        {
            if args.data.prop("items").length().to_number() > 2.0 {
                return Err(Error::api(
                    "At most 2",
                    status_code(
                        (if args.data.prop("items").length().to_number() > 4.0 {
                            Some(json!({ "status": 413 }))
                        } else {
                            None
                        })
                        .prop("status")
                        .defined_or(409),
                    )?,
                )
                .with_name("TooMuch"));
            }
            let _ = args.data.prop("items").length();
        }
        Ok(())
    }) {
        return Some(
            Document::new()
                .with("name", error.name.to_string())
                .with("own", error.is("TooMuch")),
        );
    }
    Some(document! { "name": null })
}

pub fn later_before_change_4(args: BeforeChangeArgs) -> Result<Option<Document>> {
    if !args.data.prop("vat").is_truthy() {
        return Err(Error::api(
            format!(
                "Closed for {}",
                args.data
                    .prop("name")
                    .truthy_or(None::<Value>)
                    .defined_or("nobody")
                    .to_text()
            ),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .with_data(
            Document::new().with(
                "name",
                args.data
                    .prop("name")
                    .truthy_or(None::<Value>)
                    .defined_or("nobody"),
            ),
        ));
    }
    Ok(Some(args.data))
}

pub fn later_before_change_5(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut errors: Option<Value> = Some(json!([]));
    if !args.data.prop("name").is_truthy() {
        errors.append(json!({ "message": "Required", "path": "name" }));
    }
    for (item, index) in args
        .data
        .prop("items")
        .list()
        .into_iter()
        .flatten()
        .zip(0i64..)
    {
        if !item.prop("price").to_number().is_above(0.0) {
            errors.append(
                Document::new()
                    .with("message", "Too cheap")
                    .with("path", format!("items.{}.price", index)),
            );
        }
    }
    if errors.length().to_number() > 0.0 {
        return Err(Error::validation(
            &I18n::default(),
            Some(Entity::Collection("later")),
            None,
            field_errors(&errors),
        ));
    }
    Ok(Some(args.data))
}

pub fn later_before_change_6(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut url = Url::based("/search?page=2&tag=x#top", "https://example.com:8080/shop/")?;
    for tag in args.data.prop("tags").list().into_iter().flatten() {
        url.append_param("tag", tag);
    }
    url.set_param("name", args.data.prop("name"));
    url.delete_param("page");
    Ok(Some(
        Document::new()
            .with("href", url.href())
            .with("host", url.host())
            .with("path", url.pathname())
            .with("port", url.port())
            .with("search", url.search())
            .with("hash", url.hash())
            .with("origin", url.origin())
            .with("name", url.query_param("name"))
            .with("none", url.query_param("none"))
            .with("isOwn", url.hostname() == "example.com"),
    ))
}

pub fn later_before_change_7(args: BeforeChangeArgs) -> Result<Option<Document>> {
    let mut url = Url::new(format!(
        "https://example.com/{}",
        args.data.prop("name").to_text()
    ))?;
    url.set_pathname(format!("/a/{}", args.data.prop("tags").join("/").to_text()));
    url.set_hash(args.data.prop("name"));
    url.set_search("");
    Ok(Some(
        Document::new()
            .with("url", url.to_string())
            .with("text", url.to_string())
            .with("isKnown", Url::is_known(args.data.prop("name"))),
    ))
}

pub fn later_before_change_8(args: BeforeChangeArgs) -> Option<Document> {
    match run(|| -> Result<_> {
        Ok(Some(Document::new().with(
            "host",
            Url::new(args.data.prop("name"))?.hostname(),
        )))
    }) {
        Ok(value) => value,
        Err(_) => Some(document! { "host": null }),
    }
}

pub fn later_before_change_9(args: BeforeChangeArgs) -> Option<Document> {
    Some(
        Document::new()
            .with(
                "codes",
                args.data.prop("items").list().map(|items| {
                    items
                        .iter()
                        .map(|item| {
                            Some(Value::from(format!(
                                "{}-{}",
                                in_radix(item.prop("price").to_number() * 100.0, 16),
                                in_radix(item.prop("id").to_number(), 2)
                            )))
                        })
                        .collect::<Value>()
                }),
            )
            .with(
                "half",
                in_radix(add(0.1, args.data.prop("items").length()), 36),
            )
            .with("count", args.data.prop("items").length().to_text())
            .with(
                "keys",
                args.data.prop("items").list().map(|items| {
                    items
                        .iter()
                        .zip(0i64..)
                        .map(|(_, index)| Some(Value::from(index.to_string())))
                        .collect::<Value>()
                }),
            ),
    )
}

pub fn later_before_change_10(args: BeforeChangeArgs) -> Option<Document> {
    let day = time_of(args.data.prop("start"));
    let mut next = day;
    next = set_utc_month(next, [get_utc_month(next) + 1.0, 1.0]);
    Some(
        Document::new()
            .with("days", (((next - day) / 86400000.0) + 0.5).floor())
            .with(
                "isEven",
                !f64::from(to_int32(get_utc_date(day)) & to_int32(1)).is_truthy(),
            ),
    )
}
