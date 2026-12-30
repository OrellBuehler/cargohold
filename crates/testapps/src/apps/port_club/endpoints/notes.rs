use cargohold::{
    DeleteById, Document, Endpoint, Find, LocalApi, Req, Response, Result, Value, field,
    http::StatusCode,
    js::{
        Assign, Connections, ErrorPart, Js, Prop, commit_transaction, in_background,
        init_transaction, kill_transaction, read_json, request_url, run_async,
    },
    json, json_response,
};

use crate::apps::port_club::lib::later;

pub fn note_all() -> Endpoint {
    Endpoint::post("/note-all", note_all_handler)
}

async fn note_all_handler(mut req: Req) -> Result<Response> {
    let source = read_json(&req).await?;
    let is_own = init_transaction(&mut req).await?;
    later::hold_all(
        &req,
        Some(&json!(7)),
        source
            .prop("names")
            .defined_or(json!([]))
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
    for name in source.prop("names").defined_or(json!([])).each().iter() {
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
