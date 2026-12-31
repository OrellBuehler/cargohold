use cargohold::{
    Endpoint, Req, Response, Result, Value,
    http::StatusCode,
    js::{
        Connections, Js, Prop, Set, Sql, keys, list_of, read_json, run, sql, sql_list, sql_number,
    },
    json, json_response,
};

fn is_reserved() -> Sql {
    if keys(json!({ "Birnen": 1, "Kiwi": 2 })).length().is_truthy() {
        sql(r#"g."name" IN ("#, [])
            .then(sql_list(
                list_of(keys(json!({ "Birnen": 1, "Kiwi": 2 })))
                    .into_iter()
                    .map(|item: Value| sql("$1", [item.to_json()])),
                &sql(", ", []),
            ))
            .then(sql(")", []))
    } else {
        sql("false", [])
    }
}

fn is_gone() -> Sql {
    sql("false", [])
}

fn free() -> Sql {
    sql("CASE WHEN ", [])
        .then(is_reserved())
        .then(sql(" THEN ", []))
        .then(sql("0", []))
        .then(sql(r#" ELSE g."stock" END"#, []))
}

pub fn free_goods() -> Endpoint {
    Endpoint::get("/free", free_goods_handler)
}

async fn free_goods_handler(req: Req) -> Result<Response> {
    let db = run(|| {
        let session = run(|| {
            if req.transaction.is_none() {
                None
            } else {
                req.cms.drizzle_session(req.transaction.as_ref())
            }
        });
        session.clone().unwrap_or_else(|| req.cms.drizzle())
    });
    let source = db
        .execute(
            sql(r#"SELECT g."id", "#, [])
                .then(free())
                .then(sql(" AS free, ", []))
                .then(is_gone())
                .then(sql(
                    r#" AS gone FROM "goods" g WHERE g."id" > $1 ORDER BY g."id""#,
                    [sql_number(
                        req.query.prop("after").defined_or(0).to_number(),
                    )],
                )),
        )
        .await?;
    json_response(StatusCode::OK, &source.prop("rows"))
}

fn below(shelves: Option<&Value>, first: Option<&Value>) -> Set {
    let mut found = Set::new(json!([first.cloned()]));
    let mut before: Option<Value> = Some(json!(0));
    while (found.len() as f64) > before.to_number() {
        before = Some(Value::from(found.len()));
        for item in shelves.each().iter() {
            if item.prop("parent").is_truthy() && found.contains(item.prop("parent")) {
                found.add(item.prop("id"));
            }
        }
    }
    found
}

fn items_on(
    first: Option<&Value>,
    items: Option<&Value>,
    shelves: Option<&Value>,
) -> Option<Value> {
    let allowed = if first.is_null() {
        None
    } else {
        Some(below(shelves, first))
    };
    items.list().map(|items| {
        items
            .iter()
            .filter(|item| {
                allowed.is_none()
                    || !item.prop("shelf").is_null()
                        && allowed
                            .as_ref()
                            .is_some_and(|own| own.contains(item.prop("shelf")))
            })
            .cloned()
            .collect::<Value>()
    })
}

pub fn shelf_items() -> Endpoint {
    Endpoint::post("/on-shelves", shelf_items_handler)
}

async fn shelf_items_handler(req: Req) -> Result<Response> {
    let source = read_json(&req).await?;
    json_response(
        StatusCode::OK,
        &source.prop("firsts").list().map(|items| {
            items
                .iter()
                .map(|first| {
                    items_on(Some(first), source.prop("items"), source.prop("shelves"))
                        .list()
                        .map(|items| {
                            items
                                .iter()
                                .map(|item| item.prop("id").cloned())
                                .collect::<Value>()
                        })
                })
                .collect::<Value>()
        }),
    )
}
