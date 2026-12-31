use cargohold::{
    Cms, Document, Endpoint, Req, Response, Result, Value,
    http::StatusCode,
    js::{
        Append, Assign, Connections, ErrorPart, Js, Prop, add, keys, listed_collections, log, run,
        run_async, sql, sql_name, table_exists,
    },
    json, json_response,
};

use crate::apps::port_club::lib::faults;

async fn count_rows(cms: &Cms) -> Result<Option<Value>> {
    let mut counts = Document::new();
    let mut missing: Option<Value> = Some(json!([]));
    for item in listed_collections(&cms.config).each().iter() {
        if !table_exists(cms, item.prop("slug")).await? {
            missing.append(item.prop("slug"));
            continue;
        }
        let source = cms
            .drizzle()
            .execute(
                sql("SELECT count(*)::int AS count FROM ", []).then(sql_name(item.prop("slug"))),
            )
            .await?;
        counts.assign(
            &item.prop("slug").to_text(),
            source.prop("rows").prop(0).prop("count"),
        );
    }
    Ok(Some(Value::from(
        Document::new()
            .with("counts", &counts)
            .with("missing", &missing),
    )))
}

pub fn health() -> Endpoint {
    Endpoint::get("/health", health_handler)
}

async fn health_handler(req: Req) -> Result<Response> {
    let source = count_rows(&req.cms).await?;
    log::info(format!(
        "{} counted",
        log::text(
            Document::new()
                .with("tables", keys(source.prop("counts")).length())
                .with("area", "club")
        )
    ));
    let last = req.cms.kv.get("last-error").await?.defined_or(Value::Null);
    let checks = req.cms.kv.get("checks").await?.defined_or(Value::Null);
    req.cms
        .kv
        .set(
            "checks",
            Value::from(Document::new().with("count", add(checks.prop("count").defined_or(0), 1))),
        )
        .await?;
    if req.query.prop("clear").is_truthy() && req.cms.kv.has("last-error").await? {
        req.cms.kv.delete("last-error").await?;
    }
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("checks", checks.prop("count").defined_or(Value::Null))
            .with("counts", source.prop("counts"))
            .with("last", &last)
            .with("message", last.prop("message").defined_or("none"))
            .with("missing", source.prop("missing")),
    )
}

pub fn fault() -> Endpoint {
    Endpoint::get("/fault", fault_handler)
}

async fn fault_handler(req: Req) -> Result<Response> {
    if let Err(error) = run_async(async {
        req.cms
            .drizzle()
            .execute(sql(
                "SELECT $1::int AS value",
                [Some(Value::from(req.query.prop("value").to_text()))],
            ))
            .await?;
        Ok(())
    })
    .await
    {
        log::warn(format!(
            "{} failed",
            log::text(
                Document::new()
                    .with(
                        "code",
                        run(|| {
                            let mut current: Option<Value> = error.error_value();
                            let mut left: Option<Value> = Some(json!(4));
                            while left.to_number() > 0.0
                                && !current.is_null()
                                && current.type_of() == "object"
                            {
                                let source = current.clone();
                                if source.prop("code").type_of() == "string" {
                                    return current;
                                }
                                current = source.prop("cause").cloned();
                                left = (left.to_number() - 1.0).to_json();
                            }
                            Some(Value::Null)
                        })
                        .prop("code")
                    )
                    .with("area", "club")
            )
        ));
        if req.query.prop("throw").is_truthy() {
            return Err(error);
        }
        return json_response(
            StatusCode::OK,
            &Document::new()
                .with(
                    "code",
                    run(|| {
                        let mut current: Option<Value> = error.error_value();
                        let mut left: Option<Value> = Some(json!(4));
                        while left.to_number() > 0.0
                            && !current.is_null()
                            && current.type_of() == "object"
                        {
                            let source = current.clone();
                            if source.prop("code").type_of() == "string" {
                                return current;
                            }
                            current = source.prop("cause").cloned();
                            left = (left.to_number() - 1.0).to_json();
                        }
                        Some(Value::Null)
                    })
                    .prop("code")
                    .defined_or(Value::Null),
                )
                .with(
                    "messages",
                    faults::messages_of(error.error_value().as_ref()),
                ),
        );
    }
    json_response(StatusCode::OK, &json!({ "code": null }))
}
