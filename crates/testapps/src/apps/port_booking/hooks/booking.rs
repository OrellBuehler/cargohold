use std::{env, sync::LazyLock};

use cargohold::{
    AfterChangeArgs, AfterDeleteArgs, BeforeChangeArgs, BeforeDeleteArgs, Count, Delete, Document,
    Error, Find, FindById, LocalApi, Operation, ReadHookArgs, Result, Value, Where, field,
    http::StatusCode,
    js::{
        Assign, Js, Map, Prop, WithParts, get_day, in_background, in_radix, iso_date, join_lists,
        now_ms, random, stringify, time_of, valid_iso_date,
    },
    json,
};

use crate::apps::port_booking::lib::{notify, time};

fn durations() -> &'static Map {
    static DURATIONS: LazyLock<Map> =
        LazyLock::new(|| Map::new(json!([["short", 30], ["long", 90]])));
    &DURATIONS
}

pub async fn plan_booking(mut args: BeforeChangeArgs) -> Result<Option<Document>> {
    let start = time_of(
        args.data
            .prop("start")
            .defined_or(args.original_doc.prop("start")),
    );
    if json!([6, 0]).includes(get_day(start)) {
        return Err(Error::api(
            format!(
                "Closed on {}",
                time::weekday_names().prop(get_day(start)).to_text()
            ),
            StatusCode::UNPROCESSABLE_ENTITY,
        )
        .with_name("Error")
        .with_parts(json!({ "code": "CLOSED" })));
    }
    if start.is_nan() {
        return Err(Error::internal("Invalid start").with_name("Error"));
    }
    let end = time_of(
        start
            + (durations()
                .get(args.data.prop("kind"))
                .defined_or(60)
                .to_number()
                * 60000.0),
    );
    if args.operation == Operation::Create && args.req.user.is_some() {
        let source = args
            .req
            .cms
            .count(
                Count::new("bookings")
                    .filter(field("user").equals(args.req.user.prop("id").cloned()).and(
                        field("start").greater_than(
                            iso_date(time_of(now_ms() - (7.0 * 86400000.0))).to_json(),
                        ),
                    ))
                    .req(&args.req)
                    .override_access(true),
            )
            .await?;
        if (source.total_docs as f64)
            >= env::var("MAX_BOOKINGS")
                .ok()
                .to_number()
                .truthy_or(5)
                .to_number()
        {
            return Err(Error::api(
                format!(
                    "You can only create {} bookings, you have {}",
                    env::var("MAX_BOOKINGS")
                        .ok()
                        .to_number()
                        .truthy_or(5)
                        .to_text(),
                    source.total_docs
                ),
                StatusCode::TOO_MANY_REQUESTS,
            )
            .with_name("QuotaError")
            .with_data(
                Document::new()
                    .with(
                        "limit",
                        env::var("MAX_BOOKINGS").ok().to_number().truthy_or(5),
                    )
                    .with("used", source.total_docs),
            ));
        }
    }
    let source_2 = args
        .req
        .cms
        .find(
            Find::new("bookings")
                .filter(Where::from(Document::new().with(
                    "and",
                    join_lists([
                        Some(json!([Some(Value::from(
                                    Document::new().with(
                                        "room",
                                        Document::new().with(
                                            "equals",
                                            (if args.data.prop("room").type_of() == "object" {
                                                args.data.prop("room").prop("id").cloned()
                                            } else {
                                                args.data.prop("room").cloned()
                                            })
                                            .or_null()
                                        )
                                    )
                                ))])),
                        (if args.original_doc.prop("id").is_truthy() {
                            Some(json!([Some(Value::from(
                                Document::new().with(
                                    "id",
                                    Document::new()
                                        .with("not_equals", args.original_doc.prop("id").or_null())
                                )
                            ))]))
                        } else {
                            Some(json!([]))
                        }),
                        Some(json!([Some(Value::from(Document::new().with(
                            "start",
                            Document::new().with("less_than", valid_iso_date(end)?)
                        )))])),
                    ]),
                )))
                .limit(200)
                .req(&args.req)
                .override_access(true),
        )
        .await?;
    let own = Document::new()
        .with("start", valid_iso_date(start)?)
        .with("end", valid_iso_date(end)?);
    let conflict = source_2.docs.iter().find(|other| {
        time_of(own.prop("start")) < time_of(other.prop("end"))
            && time_of(other.prop("start")) < time_of(own.prop("end"))
    });
    if conflict.is_some() {
        return Err(Error::api(
            "You can only create 1 bookings, you have 1",
            StatusCode::TOO_MANY_REQUESTS,
        )
        .with_name("QuotaError")
        .with_data(json!({ "limit": 1, "used": 1 })));
    }
    args.data.assign("start", own.prop("start"));
    args.data.assign("end", own.prop("end"));
    if args.operation == Operation::Create {
        let value = args.data.prop("user").defined_or(args.req.user.prop("id"));
        args.data.assign("user", value);
        args.data
            .assign("code", in_radix(random(), 36).slice(2, 8).upper_case());
    }
    Ok(Some(args.data))
}

pub fn tell_booking(args: AfterChangeArgs) -> Option<Document> {
    let changes = json!(["start", "end", "room"]).list().map(|items| {
        items
            .iter()
            .filter(|key| {
                !stringify(args.doc.prop(&key.to_text()))
                    .is(stringify(args.previous_doc.prop(&key.to_text())))
            })
            .cloned()
            .collect::<Value>()
    });
    if args.operation == Operation::Create || changes.length().is_truthy() {
        {
            let changes = changes.clone();
            let doc = args.doc.clone();
            let operation = args.operation;
            let req = args.req.clone();
            in_background(async move {
                notify::notify(
                    &req,
                    Some(&Value::from(format!("booking.{}d", operation.to_text()))),
                    Some(&Value::from(
                        Document::new()
                            .with("id", doc.prop("id"))
                            .with("changes", &changes),
                    )),
                )
                .await?;
                Ok(())
            });
        }
    }
    None
}

pub async fn protect_past(args: BeforeDeleteArgs) -> Result<()> {
    let booking = args
        .req
        .cms
        .find_by_id(
            FindById::new("bookings", args.id.to_id())
                .depth(0)
                .disable_errors(true)
                .override_access(true),
        )
        .await?;
    if booking.is_some() && time_of(booking.prop("end")) < now_ms() {
        return Err(Error::internal("Past bookings cannot be deleted").with_name("Error"));
    }
    Ok(())
}

pub async fn clean_up(args: AfterDeleteArgs) -> Result<Option<Document>> {
    args.req
        .cms
        .delete(
            Delete::new("comments")
                .filter(field("booking").equals(args.id.to_json()))
                .req(&args.req)
                .override_access(true),
        )
        .await?;
    Ok(None)
}

pub fn add_duration(args: ReadHookArgs) -> Option<Document> {
    let minutes = (time_of(args.doc.prop("end")) - time_of(args.doc.prop("start"))) / 60000.0;
    let hours = (minutes / 60.0).floor();
    Some(
        args.doc
            .clone()
            .with(
                "duration",
                format!("{}h {}m", hours.to_text(), (minutes % 60.0).to_text()),
            )
            .with(
                "day",
                time::weekday_names().prop(get_day(time_of(args.doc.prop("start")))),
            ),
    )
}
