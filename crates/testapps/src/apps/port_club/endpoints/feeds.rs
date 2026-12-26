use std::env;

use cargohold::{
    Document, Endpoint, Find, LocalApi, Req, Response, Result, Value, Where, field,
    http::StatusCode,
    js::{
        Assign, Js, Prop, Query, Set, WithHeader, entries, get_utc_month, iso_date, join_lists,
        now_ms, pattern, set_utc_month, text_response, time_of, utc_text, valid_iso_date,
    },
    json, json_response, now_iso,
    richtext::{PlaintextConverters, to_plaintext},
};

use crate::apps::port_club::lib::{list, xml};

pub async fn feed(req: Req) -> Result<Response> {
    let source = req
        .cms
        .find(
            Find::new("news")
                .limit(20)
                .sort("-publishedAt")
                .filter(field("_status").equals("published")),
        )
        .await?;
    let items = source
        .docs
        .iter()
        .map(|post| {
            json!([
                "<item>",
                xml::tag(Some(&Value::from("title")), post.prop("title")),
                xml::tag(
                    Some(&Value::from("link")),
                    Some(&Value::from(format!(
                        "{}/news/{}",
                        env::var("SITE_URL")
                            .ok()
                            .truthy_or("https://club.example.com")
                            .to_text(),
                        post.prop("slug").to_text()
                    )))
                ),
                xml::tag(
                    Some(&Value::from("description")),
                    to_plaintext(
                        post.prop("content").unwrap_or(&Value::Null),
                        &PlaintextConverters::default()
                    )
                    .slice(0, 300)
                    .as_ref()
                ),
                xml::tag(
                    Some(&Value::from("pubDate")),
                    utc_text(time_of(
                        post.prop("publishedAt").defined_or(post.prop("createdAt"))
                    ))
                    .to_json()
                    .as_ref()
                ),
                format!(
                    "<guid isPermaLink=\"false\">{}</guid>",
                    post.prop("id").to_text()
                ),
                "</item>"
            ])
            .join("")
            .to_json()
        })
        .collect::<Value>();
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rss version=\"2.0\"><channel><title>{}</title><link>{}</link>{}</channel></rss>",
        "News & more"
            .replaced_with(pattern!(r#"[<>&'"]"#, "g"), |found| xml::entities()
                .prop(&found.group(0).to_text())
                .to_text())
            .to_text(),
        env::var("SITE_URL")
            .ok()
            .truthy_or("https://club.example.com")
            .to_text(),
        items.join("").to_text()
    );
    text_response(StatusCode::OK, &xml)
        .with_header(
            "Cache-Control",
            "public, max-age=300, stale-while-revalidate=3600",
        )
        .with_header("Content-Type", "application/rss+xml; charset=utf-8")
}

pub fn calendar() -> Endpoint {
    Endpoint::get("/calendar.ics", calendar_handler)
}

async fn calendar_handler(req: Req) -> Result<Response> {
    let token = req.uri.query_param("token");
    let source = req
        .cms
        .find(
            Find::new("users")
                .limit(1)
                .filter(field("calendarToken").equals(token.to_json()))
                .override_access(true),
        )
        .await?;
    if !token.is_truthy() || source.docs.is_empty() {
        return text_response(StatusCode::NOT_FOUND, "Not found");
    }
    let teams = source
        .docs
        .first()
        .prop("teams")
        .defined_or(json!([]))
        .list()
        .map(|items| {
            items
                .iter()
                .map(|team| {
                    if team.type_of() == "object" {
                        team.prop("id").cloned()
                    } else {
                        team.to_json()
                    }
                })
                .collect::<Value>()
        });
    let source_2 = req
        .cms
        .find(
            Find::new("events")
                .depth(1)
                .pagination(false)
                .sort("start")
                .filter(Where::all_of([
                    field("start")
                        .greater_than(iso_date(time_of(now_ms() - (30.0 * 86400000.0))).to_json()),
                    Where::any_of([
                        field("team").exists(false),
                        field("team").is_in(teams.clone()),
                    ]),
                ]))
                .override_access(true),
        )
        .await?;
    let lines = {
        let mut items = Vec::new();
        for event in &source_2.docs {
            items.push(join_lists([
                Some(json!([
                    "BEGIN:VEVENT",
                    format!("UID:{}@club", event.prop("id").to_text()),
                    format!(
                        "DTSTAMP:{}",
                        valid_iso_date(time_of(event.prop("updatedAt")))?
                            .replaced(pattern!(r"[-:]|\.\d{3}", "g"), "")
                            .to_text()
                    ),
                    format!(
                        "DTSTART:{}",
                        valid_iso_date(time_of(event.prop("start")))?
                            .replaced(pattern!(r"[-:]|\.\d{3}", "g"), "")
                            .to_text()
                    ),
                    format!(
                        "DTEND:{}",
                        valid_iso_date(time_of(event.prop("end").defined_or(event.prop("start"))))?
                            .replaced(pattern!(r"[-:]|\.\d{3}", "g"), "")
                            .to_text()
                    ),
                    format!(
                        "SUMMARY:{}",
                        event
                            .prop("title")
                            .replaced(pattern!(r"([,;\\])", "g"), "\\$1")
                            .to_text()
                    )
                ])),
                (if event.prop("place").is_truthy() {
                    Some(json!([format!(
                        "LOCATION:{}",
                        event.prop("place").to_text()
                    )]))
                } else {
                    Some(json!([]))
                }),
                Some(json!(["END:VEVENT"])),
            ]));
        }
        Value::Array(items)
    }
    .flat();
    let text = join_lists([
        Some(json!([
            "BEGIN:VCALENDAR",
            "VERSION:2.0",
            "PRODID:-//club//EN"
        ])),
        lines.clone(),
        Some(json!(["END:VCALENDAR"])),
    ]);
    text_response(StatusCode::OK, text.join("\r\n"))
        .with_header("Content-Disposition", "inline; filename=\"club.ics\"")
        .with_header("Content-Type", "text/calendar")
}

pub fn program() -> Endpoint {
    Endpoint::get("/program", program_handler)
}

async fn program_handler(req: Req) -> Result<Response> {
    let month = req
        .query
        .prop("month")
        .defined_or(now_iso().slice(0, 7))
        .to_text();
    if !pattern!(r"^\d{4}-\d{2}$").test(&month) {
        return json_response(StatusCode::BAD_REQUEST, &json!({ "error": "Use YYYY-MM." }));
    }
    let start = time_of(format!("{}-01T00:00:00.000Z", month));
    let mut end = start;
    end = set_utc_month(end, [get_utc_month(end) + 1.0]);
    let source = req
        .cms
        .find(
            Find::new("events")
                .limit(500)
                .req(&req)
                .sort("start")
                .filter(
                    field("start")
                        .greater_than_equal(valid_iso_date(start)?)
                        .and(field("start").less_than(valid_iso_date(end)?)),
                ),
        )
        .await?;
    let days = list::group_by(
        Some(&source.docs.iter().cloned().collect::<Value>()),
        |event| event.prop("start").slice(0, 10),
    );
    json_response(
        StatusCode::OK,
        &Document::new()
            .with(
                "days",
                entries(&days)
                    .sorted(|one, two| one.prop(0).locale_compare(two.prop(0)))
                    .list()
                    .map(|items| {
                        items
                            .iter()
                            .map(|item| {
                                Some(Value::from(
                                    Document::new()
                                        .with("day", item.prop(0))
                                        .with(
                                            "events",
                                            item.prop(1).list().map(|items| {
                                                items
                                                    .iter()
                                                    .map(|item_2| {
                                                        Some(Value::from(
                                                            Document::new()
                                                                .with("id", item_2.prop("id"))
                                                                .with("start", item_2.prop("start"))
                                                                .with(
                                                                    "title",
                                                                    item_2.prop("title"),
                                                                ),
                                                        ))
                                                    })
                                                    .collect::<Value>()
                                            }),
                                        )
                                        .with(
                                            "full",
                                            item.prop(1).list().is_some_and(|items| {
                                                items.iter().all(|event| {
                                                    event
                                                        .prop("guests")
                                                        .length()
                                                        .defined_or(0)
                                                        .to_number()
                                                        >= (if !event.prop("places").is_nullish() {
                                                            event.prop("places").to_number()
                                                        } else {
                                                            f64::INFINITY
                                                        })
                                                })
                                            }),
                                        ),
                                ))
                            })
                            .collect::<Value>()
                    }),
            )
            .with(
                "places",
                Set::new(
                    source
                        .docs
                        .iter()
                        .map(|event| event.prop("place").cloned())
                        .collect::<Value>()
                        .list()
                        .map(|items| {
                            items
                                .iter()
                                .filter(|item| item.is_truthy())
                                .cloned()
                                .collect::<Value>()
                        }),
                )
                .values()
                .sorted_as_texts(),
            )
            .with("total", source.docs.len()),
    )
}
