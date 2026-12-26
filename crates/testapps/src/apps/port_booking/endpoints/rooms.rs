use cargohold::{
    Document, Error, Find, FindById, LocalApi, Req, Response, Result, Value, field,
    http::StatusCode,
    js::{
        Append, Assign, Js, Prop, Query, Set, When, WithHeader, add, count_of, field_error,
        join_lists, pattern, run, run_async, text_response, time_of, valid_iso_date,
    },
    json, json_response, now_iso,
};

use crate::apps::port_booking::lib::{csv, time};

pub async fn free(req: Req) -> Result<Response> {
    let room = match run_async(async {
        Ok(req
            .cms
            .find_by_id(
                FindById::new("rooms", req.route_params.prop("id").to_id())
                    .req(&req)
                    .override_access(true),
            )
            .await?
            .to_json())
    })
    .await
    {
        Ok(value) => value,
        Err(_) => Some(Value::Null),
    };
    if !room.is_truthy() {
        return Err(Error::not_found(&req.i18n));
    }
    let day = req.uri.query_param("day");
    if !day.is_truthy() || !pattern!(r"^\d{4}-\d{2}-\d{2}$").test(&day) {
        return Err(Error::validation(
            &req.i18n,
            None,
            None,
            vec![field_error("day", "Use the form YYYY-MM-DD")],
        ));
    }
    let date = time_of(format!("{}T00:00:00", day.to_text()));
    let taken = req
        .cms
        .find(
            Find::new("bookings")
                .filter(
                    field("room")
                        .equals(room.prop("id").cloned())
                        .and(field("start").greater_than_equal(valid_iso_date(date)?))
                        .and(field("start").less_than(valid_iso_date(time_of(date + 86400000.0))?)),
                )
                .pagination(false)
                .sort("start")
                .override_access(true),
        )
        .await?;
    let starts = Set::new(
        taken
            .docs
            .iter()
            .map(|doc| doc.prop("start").cloned())
            .collect::<Value>(),
    );
    let slots = time::slots_of(
        date,
        room.prop("open").truthy_or("08:00").as_ref(),
        room.prop("close").truthy_or("18:00").as_ref(),
        None,
    );
    json_response(
        StatusCode::OK,
        &Document::new().with("room", room.prop("name")).with(
            "slots",
            slots.list().map(|items| {
                items
                    .iter()
                    .filter(|slot| !starts.contains(slot))
                    .cloned()
                    .collect::<Value>()
            }),
        ),
    )
}

pub async fn export_bookings(req: Req) -> Result<Response> {
    if req.user.is_none() || !req.user.prop("roles").includes("admin") {
        return Err(Error::forbidden(&req.i18n));
    }
    let mut rows: Option<Value> = Some(json!([]));
    let mut page: Option<Value> = Some(json!(1));
    loop {
        let result = req
            .cms
            .find(
                Find::new("bookings")
                    .limit(500)
                    .when_some(count_of(&page), |query, own| query.page(own))
                    .depth(1)
                    .req(&req)
                    .override_access(true),
            )
            .await?;
        rows.append_all(
            result
                .docs
                .iter()
                .map(|item| {
                    Some(Value::from(
                        Document::new()
                            .with("id", item.prop("id"))
                            .with("start", item.prop("start"))
                            .with("end", item.prop("end"))
                            .with("room", item.prop("room").prop("name"))
                            .with("user", item.prop("user").prop("email")),
                    ))
                })
                .collect::<Value>(),
        );
        if !result.info.has_next_page {
            break;
        }
        page = Some(add(&page, 1));
    }
    let csv = run(|| -> String {
        let header = json!([
            csv::escape(Some(&Value::from("ID"))),
            csv::escape(Some(&Value::from("Start"))),
            csv::escape(Some(&Value::from("End"))),
            csv::escape(Some(&Value::from("Room"))),
            csv::escape(Some(&Value::from("User")))
        ])
        .join(",");
        let lines = rows.list().map(|items| {
            items
                .iter()
                .map(|row| {
                    json!([
                        csv::escape(row.prop("id")),
                        csv::escape(
                            row.prop("start")
                                .to_text()
                                .slice(0, 16)
                                .replaced("T", " ")
                                .to_json()
                                .as_ref()
                        ),
                        csv::escape(row.prop("end")),
                        csv::escape(row.prop("room")),
                        csv::escape(row.prop("user"))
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
    let name = format!("bookings-{}.csv", now_iso().slice(0, 10).to_text());
    text_response(StatusCode::OK, &csv)
        .with_header("Content-Type", "text/csv; charset=utf-8")
        .with_header(
            "Content-Disposition",
            format!("attachment; filename=\"{}\"", name),
        )
}
