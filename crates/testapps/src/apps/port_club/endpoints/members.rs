use cargohold::{
    Create, Document, Endpoint, Error, Find, FindById, LocalApi, Req, Response, Result, UpdateById,
    Value, Where, document, field,
    http::StatusCode,
    js::{
        Append, Assign, Js, Map, Prop, add, commit_transaction, from_entries, init_transaction,
        join_lists, kill_transaction, largest, log, pattern, random_uuid, run_async, smallest,
        text_of,
    },
    json, json_response, read_data,
};

use crate::apps::port_club::lib::list;

fn parse_line(line: Option<&Value>) -> Option<Value> {
    let mut cells: Option<Value> = Some(json!([]));
    let mut cell: Option<Value> = Some(Value::from(""));
    let mut quoted: Option<Value> = Some(Value::from(false));
    for letter in line.each().iter() {
        if letter.is("\"") {
            quoted = Some(Value::from(!quoted.is_truthy()));
        } else if letter.is(";") && !quoted.is_truthy() {
            cells.append(cell.trimmed());
            cell = Some(Value::from(""));
        } else {
            cell = Some(add(&cell, letter));
        }
    }
    cells.append(cell.trimmed());
    cells
}

pub fn import_members() -> Endpoint {
    Endpoint::post("/import", import_members_handler)
}

async fn import_members_handler(mut req: Req) -> Result<Response> {
    if json!(["guest", "member", "coach", "board", "admin"])
        .index_of(req.user.prop("rank").defined_or("guest"))
        < json!(["guest", "member", "coach", "board", "admin"]).index_of("board")
    {
        return Err(Error::api("Not allowed", StatusCode::FORBIDDEN));
    }
    req = read_data(&req).await?;
    if req.file.is_none() {
        return Err(Error::api("Send a CSV file.", StatusCode::BAD_REQUEST));
    }
    let source = text_of(
        &req.file
            .as_ref()
            .map(|file| file.data.clone())
            .unwrap_or_default(),
        "utf8",
    )
    .replaced(pattern!(r"^\uFEFF"), "")
    .split(pattern!(r"\r?\n"))
    .list()
    .map(|items| {
        items
            .iter()
            .filter(|line| line.trimmed().is_truthy())
            .cloned()
            .collect::<Value>()
    });
    let lines = source.slice(1, None::<Value>);
    let names = parse_line(source.prop(0));
    let missing = json!(["firstName", "lastName", "email", "birthday"])
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|column| !names.includes(column))
                .cloned()
                .collect::<Value>()
        });
    if missing.length().is_truthy() {
        return Err(Error::api(
            format!("Missing columns: {}", missing.join(", ").to_text()),
            StatusCode::BAD_REQUEST,
        ));
    }
    let rows = {
        let mut items = Vec::new();
        for line in lines.list().into_iter().flatten() {
            let cells = parse_line(Some(line));
            items.push(Value::from(from_entries(names.list().map(|items| {
                items
                    .iter()
                    .zip(0i64..)
                    .map(|(name, index_2)| {
                        Some(json!([
                            name.to_json(),
                            cells.prop(index_2).truthy_or(Value::Null)
                        ]))
                    })
                    .collect::<Value>()
            }))));
        }
        Value::Array(items)
    };
    let mut result = document! { "created": 0, "errors": [], "updated": 0 };
    let is_owner = init_transaction(&mut req).await?;
    if let Err(error) = run_async(async {
        for (group, part) in list::chunk(Some(&rows), Some(&json!(50)))
            .list()
            .into_iter()
            .flatten()
            .zip(0i64..)
        {
            let source_2 = req
                .cms
                .find(
                    Find::new("users")
                        .limit(50)
                        .req(&req)
                        .filter(field("email").is_in(group.list().map(|items| {
                            items
                                .iter()
                                .map(|row| row.prop("email").cloned())
                                .collect::<Value>()
                        })))
                        .override_access(true),
                )
                .await?;
            let ids = Map::new(
                source_2
                    .docs
                    .iter()
                    .map(|user| {
                        Some(json!([
                            user.prop("email").cloned(),
                            user.prop("id").cloned()
                        ]))
                    })
                    .collect::<Value>(),
            );
            for (row, index_2) in group.list().into_iter().flatten().zip(0i64..) {
                let line_2 = (((part as f64) * 50.0) + (index_2 as f64)) + 2.0;
                if !row.prop("email").is_truthy() {
                    result.append_at(
                        &["errors"],
                        Document::new()
                            .with("line", line_2)
                            .with("message", "No email address"),
                    );
                    continue;
                }
                let id = ids.get(row.prop("email")).cloned();
                if id.is_truthy() {
                    req.cms
                        .update_by_id(
                            UpdateById::new("users", id.to_id(), row.to_object())
                                .req(&req)
                                .override_access(true),
                        )
                        .await?;
                    let value = add(result.prop("updated"), 1);
                    result.assign("updated", value);
                } else {
                    req.cms
                        .create(
                            Create::new(
                                "users",
                                Document::new()
                                    .with_all(row)
                                    .with("password", random_uuid())
                                    .with("rank", "member"),
                            )
                            .disable_verification_email(true)
                            .req(&req)
                            .override_access(true),
                        )
                        .await?;
                    let value = add(result.prop("created"), 1);
                    result.assign("created", value);
                }
            }
        }
        if is_owner {
            commit_transaction(&mut req).await?;
        }
        Ok(())
    })
    .await
    {
        kill_transaction(&mut req).await?;
        log::error(format!("{} Import failed", error));
        return Err(error);
    }
    json_response(
        if result.prop("errors").length().is_truthy() {
            StatusCode::MULTI_STATUS
        } else {
            StatusCode::OK
        },
        &result,
    )
}

pub fn search() -> Endpoint {
    Endpoint::get("/search", search_handler)
}

async fn search_handler(req: Req) -> Result<Response> {
    let text = req
        .query
        .prop("q")
        .if_present(|value| value.to_text())
        .trimmed()
        .defined_or("");
    if text.length().to_number() < 2.0 {
        return json_response(StatusCode::OK, &json!({ "results": [] }));
    }
    let limit = smallest([
        largest([
            req.query
                .prop("limit")
                .to_number()
                .truthy_or(10)
                .to_number(),
            1.0,
        ]),
        50.0,
    ]);
    let found = {
        let mut items = Vec::new();
        for item in json!([
            { "fields": ["title", "place"], "slug": "events" },
            { "fields": ["title", "slug"], "slug": "news" },
            { "fields": ["name"], "slug": "teams" },
        ])
        .list()
        .into_iter()
        .flatten()
        {
            let source = req
                .cms
                .find(
                    Find::new(item.prop("slug").to_text())
                        .depth(0)
                        .limit(limit as i64)
                        .req(&req)
                        .filter(Where::from(Document::new().with(
                            "or",
                            item.prop("fields").list().map(|items| {
                                items
                                    .iter()
                                    .map(|field| {
                                        Some(Value::from(Document::new().with(
                                            &field.to_text(),
                                            Document::new().with("like", text.or_null()),
                                        )))
                                    })
                                    .collect::<Value>()
                            }),
                        ))),
                )
                .await?;
            items.push(
                source
                    .docs
                    .iter()
                    .map(|doc| {
                        Some(Value::from(
                            Document::new()
                                .with("id", doc.prop("id"))
                                .with(
                                    "score",
                                    if doc.has("title")
                                        && doc
                                            .prop("title")
                                            .lower_case()
                                            .starts_with(text.lower_case())
                                    {
                                        Some(json!(2))
                                    } else {
                                        Some(json!(1))
                                    },
                                )
                                .with(
                                    "title",
                                    if doc.has("title") {
                                        doc.prop("title").cloned()
                                    } else {
                                        doc.prop("name").cloned()
                                    },
                                )
                                .with("type", item.prop("slug")),
                        ))
                    })
                    .collect::<Value>(),
            );
        }
        Value::Array(items)
    };
    let results = found
        .flat()
        .sorted(|a, b| {
            (b.prop("score").to_number() - a.prop("score").to_number())
                .truthy_or(a.prop("title").locale_compare(b.prop("title")))
                .to_number()
        })
        .slice(0, limit);
    json_response(StatusCode::OK, &Document::new().with("results", &results))
}

pub fn sign_up() -> Endpoint {
    Endpoint::post("/:id/sign-up", sign_up_handler)
}

async fn sign_up_handler(req: Req) -> Result<Response> {
    if req.user.is_none() {
        return Err(Error::api("Log in first.", StatusCode::UNAUTHORIZED));
    }
    let event = req
        .cms
        .find_by_id(
            FindById::new("events", req.route_params.prop("id").to_id())
                .depth(0)
                .disable_errors(true)
                .req(&req)
                .override_access(true),
        )
        .await?;
    if event.is_none() {
        return Err(Error::api(
            "This event does not exist.",
            StatusCode::NOT_FOUND,
        ));
    }
    let guests = event.prop("guests").defined_or(json!([]));
    let waiting = event.prop("waiting").defined_or(json!([]));
    if join_lists([guests.clone(), waiting.clone()]).includes(req.user.prop("id")) {
        return json_response(
            StatusCode::OK,
            &json!({ "message": "You are on the list already." }),
        );
    }
    let is_full =
        !event.prop("places").is_nullish() && guests.length().is_at_least(event.prop("places"));
    let list = if is_full { "waiting" } else { "guests" };
    let updated = req
        .cms
        .update_by_id(
            UpdateById::new(
                "events",
                event.prop("id").to_id(),
                Document::new().with(
                    list,
                    join_lists([
                        (if is_full {
                            waiting.clone()
                        } else {
                            guests.clone()
                        }),
                        Some(json!([req.user.prop("id").cloned()])),
                    ]),
                ),
            )
            .req(&req)
            .override_access(true),
        )
        .await?;
    json_response(
        StatusCode::CREATED,
        &Document::new()
            .with(
                "free",
                if event.prop("places").is_truthy() {
                    (event.prop("places").to_number()
                        - updated.prop("guests").length().defined_or(0).to_number())
                    .to_json()
                } else {
                    Some(Value::Null)
                },
            )
            .with("list", list),
    )
}
