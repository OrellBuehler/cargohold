use cargohold::{
    DeleteById, Document, Endpoint, Error, Find, LocalApi, Req, Response, Result, Value, field,
    http::StatusCode,
    js::{
        Assign, Connections, ErrorPart, Js, Prop, WithParts, add, commit_transaction,
        in_background, init_transaction, kill_transaction, log, read_json, request_url, run,
        run_async, time_of, valid_iso_date,
    },
    json, json_response,
};

use crate::apps::port_club::lib::later;

pub fn note_all() -> Endpoint {
    Endpoint::post("/note-all", note_all_handler)
}

async fn note_all_handler(mut req: Req) -> Result<Response> {
    let source = read_json(&req).await?;
    let names = source.prop("names").given_or(json!([]));
    let is_own = init_transaction(&mut req).await?;
    later::hold_all(
        &req,
        Some(&json!(7)),
        names
            .list()
            .map(|items| {
                items
                    .iter()
                    .map(|name| name.length().to_json())
                    .collect::<Value>()
            })
            .as_ref(),
    )
    .await?;
    for name in names.each().iter() {
        later::after_commit(&req, {
            let name = name.clone();
            let req = req.clone();
            async move {
                let name = &name;
                {
                    let name = name.clone();
                    let req = req.clone();
                    in_background(async move {
                        later::note_later(&req.cms, Some(&name)).await?;
                        Ok(())
                    });
                }
                Ok(())
            }
        });
    }
    later::note_later_2(&req.cms, Some(&Value::from("inside")), &req).await?;
    if source.prop("fail").is_truthy() {
        kill_transaction(&mut req).await?;
    } else if is_own {
        commit_transaction(&mut req).await?;
    }
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("isOpen", req.transaction.is_some())
            .with("isOwn", is_own)
            .with(
                "places",
                later::places_of(Some(&json!(7)), Some(&json!([30, 4, 4, 12])))?,
            ),
    )
}

pub fn notes() -> Endpoint {
    Endpoint::get("/notes", notes_handler)
}

async fn notes_handler(req: Req) -> Result<Response> {
    let source = req
        .cms
        .find(
            Find::new("audit-log")
                .limit(20)
                .sort("document")
                .filter(field("action").equals("noted"))
                .override_access(true),
        )
        .await?;
    if req.query.prop("clear").is_truthy() {
        for item in &source.docs {
            req.cms
                .delete_by_id(
                    DeleteById::new("audit-log", item.prop("id").to_id()).override_access(true),
                )
                .await?;
        }
    }
    let source_2 = req
        .cms
        .find(
            Find::new("audit-log")
                .limit(1)
                .filter(field("action").equals("noted"))
                .override_access(true),
        )
        .await?;
    json_response(
        StatusCode::OK,
        &Document::new().with("left", source_2.docs.len()).with(
            "names",
            source
                .docs
                .iter()
                .map(|item_2| item_2.prop("document").cloned())
                .collect::<Value>(),
        ),
    )
}

pub fn counts() -> Endpoint {
    Endpoint::post("/counts", counts_handler)
}

async fn counts_handler(req: Req) -> Result<Response> {
    let source = read_json(&req).await?;
    let kind = source.prop("kind").given_or("plain");
    let name = source.prop("name").given_or("none");
    let mut running = later::lock_running();
    let started = json!([1, 2]).list().map(|items| items.iter().map(|_| run(|| {
        let key = format!("{}/{}", kind.to_text(), name.to_text());
        let step = source.prop("step").given_or(1);
        if running.contains(&key) {
            return Some(Value::from(false));
        }
        running.add(&key);
        {
            let cms = req.cms.clone();
            let key = key.clone();
            let step = step.clone();
            in_background(async move {
                if let Err(error) = run_async(async {
                    let source = cms.kv.get(&key.to_string()).await?.defined_or(Value::Null).defined_or(json!({}));
                    let times = source.prop("times").given_or(0);
                    if times.to_number() >= 4.0 {
                        return Err(Error::internal("Too often").with_name("Error").with_parts(json!({ "cause": Document::new().with("times", &times) })));
                    }
                    cms.kv.set(&key.to_string(), Value::from(Document::new().with("times", add(&times, &step)))).await?;
                    Ok(())
                }).await {
                    log::warn(format!("{} Not counted", log::text(Document::new().with("error", error.error_text()).with("key", &key))));
                }
                let mut running = later::lock_running();
                running.delete(&key);
                Ok(())
            });
        }
        Some(Value::from(true))
    })).collect::<Value>());
    drop(running);
    let value = later::count_of_2(
        &req.cms,
        Some(&Value::from(format!(
            "{}/{}",
            kind.to_text(),
            name.to_text()
        ))),
    )
    .await?;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with(
                "day",
                valid_iso_date(
                    (if source.prop("from").is_truthy() {
                        Some(time_of(source.prop("from")))
                    } else {
                        None
                    })
                    .unwrap_or_else(|| time_of(0)),
                )?,
            )
            .with("kind", &kind)
            .with("started", &started)
            .with("value", &value),
    )
}

pub fn raw() -> Endpoint {
    Endpoint::get("/raw", raw_handler)
}

async fn raw_handler(req: Req) -> Result<Response> {
    let source = req
        .cms
        .drizzle()
        .query(
            "SELECT \"name\", \"stock\" FROM \"goods\" WHERE \"id\" = ANY($1::int[]) \
        ORDER BY \"id\"",
            json!([Js::split(&req.query.prop("ids").to_text(), ",")
                .list()
                .map(|items| items
                    .iter()
                    .map(|item| item.to_number().to_json())
                    .collect::<Value>())]),
        )
        .await?;
    let mut url = request_url(&req)?;
    url.delete_param("ids");
    if let Err(error) = run_async(async {
        req.cms
            .drizzle()
            .query(
                "INSERT INTO \"numbers\" (\"key\", \"value\") VALUES ($1, 1), ($1, 2)",
                json!(["twice"]),
            )
            .await?;
        Ok(())
    })
    .await
    {
        return json_response(
            StatusCode::OK,
            &Document::new()
                .with("code", error.part("code"))
                .with("constraint", error.part("constraint"))
                .with("path", format!("{}{}", url.pathname(), url.search()))
                .with("rowCount", source.prop("rowCount"))
                .with("rows", source.prop("rows")),
        );
    }
    json_response(
        StatusCode::OK,
        &Document::new().with("rows", source.prop("rows")),
    )
}
