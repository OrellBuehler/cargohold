use cargohold::{
    Create, Document, Endpoint, Error, Find, FindById, LocalApi, Req, Response, Result, Select,
    UpdateById, Value, document,
    http::StatusCode,
    js::{
        Assign, Connections, ErrorPart, Js, Prop, Query, Sql, Url, add, basename,
        decode_uri_component, entries, extname, from_entries, keys, log, run_async, sql, sql_list,
        sql_name, sql_number,
    },
    json, json_response,
};

use crate::apps::port_club::lib::db;

pub fn by_team() -> Endpoint {
    Endpoint::get("/by-team", by_team_handler)
}

async fn by_team_handler(req: Req) -> Result<Response> {
    let db = db::database_of(&req);
    let mut parts: Vec<Sql> = vec![sql(r#"o."title" IS NOT NULL"#, [])];
    if req.query.prop("team").is_truthy() {
        parts.push(sql(r#"t."name" = $1"#, [req.query.prop("team").cloned()]));
    }
    let ids = Js::split(&req.query.prop("ids").defined_or("").to_text(), ",")
        .list()
        .map(|items| {
            items
                .iter()
                .filter(|item| item.is_truthy())
                .cloned()
                .collect::<Value>()
        })
        .list()
        .map(|items| {
            items
                .iter()
                .map(|item| item.to_number().to_json())
                .collect::<Value>()
        });
    if ids.length().is_truthy() {
        parts.push(sql(r#"o."id" IN $1"#, [ids]));
    }
    let result = db
        .execute(
            sql(
                r#"
      SELECT t."name", COUNT(o."id")::int AS count, SUM(o."left") AS "left", MAX(o."title") AS last
      FROM "orders" o LEFT JOIN "teams" t ON o."team_id" = t."id"
      WHERE "#,
                [],
            )
            .then(sql_list(parts.clone(), &sql(" AND ", [])))
            .then(sql(
                r#"
      GROUP BY t."id" ORDER BY LOWER(t."name") LIMIT $1"#,
                [sql_number(
                    req.query.prop("limit").defined_or(10).to_number(),
                )],
            )),
        )
        .await?;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("count", result.prop("rowCount"))
            .with("docs", result.prop("rows").defined_or(json!([]))),
    )
}

pub fn types() -> Endpoint {
    Endpoint::get("/types", types_handler)
}

async fn types_handler(req: Req) -> Result<Response> {
    let source = req
        .cms
        .drizzle()
        .execute(sql(
            r#"
      SELECT 1 AS int, 2::bigint AS big, 1.50::numeric AS numeric, 0.1::float8 AS double, 'a' AS text,
        true AS bool, null AS nothing, '{"a":[1,null]}'::jsonb AS json, '[1]'::json AS list,
        '2026-01-02T03:04:05.678Z'::timestamptz AS at, '{1,2}'::int[] AS ints, '{a,b}'::text[] AS texts,
        '7f1c6f2e-0a3c-4b5e-9d55-0d2f3c1b2a19'::uuid AS uuid, 1 AS same, 2 AS same"#,
            [],
        ))
        .await?;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("first", source.prop("rows").prop(0))
            .with("keys", keys(source.prop("rows").prop(0)))
            .with(
                "kinds",
                entries(source.prop("rows").prop(0)).list().map(|items| {
                    items
                        .iter()
                        .map(|item| {
                            Some(Value::from(format!(
                                "{}: {}",
                                item.prop(0).to_text(),
                                item.prop(1).type_of()
                            )))
                        })
                        .collect::<Value>()
                }),
            )
            .with(
                "sum",
                add(
                    source.prop("rows").prop(0).prop("int"),
                    source.prop("rows").prop(0).prop("big"),
                ),
            ),
    )
}

fn values_2(req: &Req) -> Option<Value> {
    Some(Value::from(
        Document::new()
            .with("bool", true)
            .with("missing", req.query.prop("missing"))
            .with("number", 1.5)
            .with("nothing", Value::Null)
            .with("text", format!("it's {}", req.query.prop("name").to_text())),
    ))
}

pub fn details() -> Endpoint {
    Endpoint::get("/details", details_handler)
}

async fn details_handler(req: Req) -> Result<Response> {
    let source = values_2(&req);
    let source_2 = req
        .cms
        .drizzle()
        .execute(
            sql(
                r#"
      SELECT $1::bool AS bool, $2::numeric AS number, $3::text AS text,
        $4::text AS nothing, "#,
                [
                    source.prop("bool").cloned(),
                    source.prop("number").cloned(),
                    source.prop("text").cloned(),
                    source.prop("nothing").cloned(),
                ],
            )
            .then(sql_name("g"))
            .then(sql(r#"."name", "#, []))
            .then(sql("1 + 1", []))
            .then(sql(
                r#" AS two
      FROM "goods" g ORDER BY g."id""#,
                [],
            )),
        )
        .await?;
    let added = req
        .cms
        .drizzle()
        .execute(sql(
            r#"INSERT INTO "numbers" ("key", "value") VALUES ($1, 5) ON CONFLICT DO NOTHING"#,
            [Some(Value::from(format!(
                "key:{}",
                req.query.prop("name").to_text()
            )))],
        ))
        .await?;
    let changed = req
        .cms
        .drizzle()
        .execute(sql(
            r#"UPDATE "numbers" SET "value" = "value" + $1 WHERE "key" LIKE $2"#,
            [Some(json!(2)), Some(Value::from("key:%"))],
        ))
        .await?;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("added", added.prop("rowCount"))
            .with("changed", changed.prop("rowCount"))
            .with("rows", source_2.prop("rows")),
    )
}

fn query(kind: Option<&Value>) -> Sql {
    if kind.is("unique") {
        return sql(
            r#"INSERT INTO "numbers" ("key", "value") VALUES ('orders', $1)"#,
            [Some(json!(7))],
        );
    }
    if kind.is("empty") {
        return sql(
            r#"INSERT INTO "numbers" ("key", "value") VALUES ($1, 1)"#,
            [Some(Value::Null)],
        );
    }
    if kind.is("column") {
        return sql(r#"SELECT "nope" FROM "numbers""#, []);
    }
    if kind.is("type") {
        return sql("SELECT $1::int", [Some(Value::from("abc"))]);
    }
    sql("SELEC $1, $2", [Some(json!(1)), Some(Value::from("b"))])
}

fn answer(error: Option<&Error>) -> Result<Response> {
    if error.is_none() {
        return json_response(StatusCode::OK, &"not an object");
    }
    let parts = Document::new()
        .with("code", error.part("cause").prop("code"))
        .with("constraint", error.part("cause").prop("constraint"))
        .with("detail", error.part("cause").prop("detail"))
        .with("message", error.part("cause").prop("message"))
        .with("table", error.part("cause").prop("table"));
    json_response(
        StatusCode::CONFLICT,
        &Document::new()
            .with("code", error.part("code"))
            .with("hasCode", !error.part("code").is_undefined())
            .with(
                "message",
                error.as_ref().map(|error| error.message.as_str()),
            )
            .with("name", error.as_ref().map(|error| &*error.name))
            .with("parts", &parts),
    )
}

pub fn errors() -> Endpoint {
    Endpoint::get("/errors", errors_handler)
}

async fn errors_handler(req: Req) -> Result<Response> {
    if let Err(error) = run_async(async {
        req.cms
            .drizzle()
            .execute(query(req.query.prop("kind")))
            .await?;
        Ok(())
    })
    .await
    {
        if error.part("cause").prop("code").is("23505") {
            log::info("taken");
        }
        return answer(Some(&error));
    }
    json_response(StatusCode::OK, &json!({ "ok": true }))
}

pub fn refused() -> Endpoint {
    Endpoint::get("/refused", refused_handler)
}

async fn refused_handler(req: Req) -> Result<Response> {
    if req.query.prop("kind").is("create") {
        if let Err(error) = run_async(async {
            req.cms
                .create(Create::new(
                    "numbers",
                    document! { "key": "orders", "value": 1 },
                ))
                .await?;
            Ok(())
        })
        .await
        {
            return answer(Some(&error));
        }
    }
    req.cms
        .drizzle()
        .execute(query(req.query.prop("kind")))
        .await?;
    json_response(StatusCode::OK, &json!({ "ok": true }))
}

fn link_of(value: Option<&Value>) -> Option<Url> {
    if value.type_of() != "string" {
        return None;
    }
    Url::new(value).ok()
}

pub fn extremes() -> Endpoint {
    Endpoint::get("/links", extremes_handler)
}

async fn extremes_handler(req: Req) -> Result<Response> {
    let source = req.cms.find(Find::new("goods").sort("id")).await?;
    json_response(StatusCode::OK, &{
        let mut items = Vec::new();
        for item in &source.docs {
            let url = link_of(item.prop("link"));
            let Some(url) = url else {
                items.push(Value::from(Document::new().with("name", item.prop("name"))));
                continue;
            };
            let file = basename(url.pathname(), None::<String>)?;
            items.push(Value::from(
                Document::new()
                    .with("file", &file)
                    .with("host", url.hostname())
                    .with("isSafe", url.port().to_number().is_safe_integer())
                    .with("name", item.prop("name").lower_case())
                    .with(
                        "page",
                        if url.query_param("page").is_some() {
                            url.query_param("page").to_json()
                        } else {
                            Some(Value::from("none"))
                        },
                    )
                    .with("text", decode_uri_component(&file)?)
                    .with("type", extname(&file)?),
            ));
        }
        Value::Array(items)
    })
}

pub fn count_reads() -> Endpoint {
    Endpoint::get("/reads", count_reads_handler)
}

async fn count_reads_handler(req: Req) -> Result<Response> {
    let first = req
        .cms
        .find(
            Find::new("orders")
                .depth(1)
                .limit(2)
                .populate([
                    ("goods".into(), Select(document! { "stock": true })),
                    ("teams".into(), Select(document! { "name": true })),
                ])
                .req(&req)
                .sort("id"),
        )
        .await?;
    let second = req
        .cms
        .find(Find::new("orders").limit(1).req(&req).sort("-id"))
        .await?;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with(
                "context",
                from_entries(json!(["read", "create"]).list().map(|items| {
                    items
                        .iter()
                        .map(|name| {
                            Some(json!([
                                name.to_json(),
                                req.context
                                    .get(&format!("count:{}", name.to_text()))
                                    .defined_or(Value::Null)
                            ]))
                        })
                        .collect::<Value>()
                })),
            )
            .with("first", first.docs.iter().cloned().collect::<Value>())
            .with("old", req.context.get("old"))
            .with(
                "second",
                second
                    .docs
                    .iter()
                    .map(|doc| doc.prop("seen").cloned())
                    .collect::<Value>(),
            ),
    )
}

pub fn draft_only() -> Endpoint {
    Endpoint::post("/:id/rename", draft_only_handler)
}

async fn draft_only_handler(req: Req) -> Result<Response> {
    let id = req.route_params.prop("id").to_number();
    let doc = req
        .cms
        .update_by_id(
            UpdateById::new("orders", id.to_id(), document! { "title": "Changed" }).req(&req),
        )
        .await?;
    let published = req
        .cms
        .find_by_id(FindById::new("orders", id.to_id()))
        .await?;
    let newest = req
        .cms
        .find_by_id(FindById::new("orders", id.to_id()).draft(true))
        .await?;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("newest", newest.prop("title"))
            .with("published", published.prop("title"))
            .with("title", doc.prop("title")),
    )
}
