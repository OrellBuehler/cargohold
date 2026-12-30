use cargohold::{
    Document, Endpoint, Error, FindById, LocalApi, Req, Response, Result, UpdateById, Value,
    http::StatusCode,
    js::{
        Append, Assign, Js, Prop, add, big_add, big_divide, big_int, big_power, big_remainder,
        big_text, read_json, roll_back_if_open, run_async,
    },
    json, json_response,
};

use crate::apps::port_club::lib::claims;

async fn change(req: &Req, id: Option<&Value>, by: Option<&Value>) -> Result<Option<Value>> {
    let good = req
        .cms
        .find_by_id(FindById::new("goods", id.to_id()).req(req))
        .await?;
    let stock = add(good.prop("stock").defined_or(0), by);
    let source = req
        .cms
        .update_by_id(
            UpdateById::new("goods", id.to_id(), Document::new().with("stock", &stock)).req(req),
        )
        .await?;
    Ok(Some(Value::from(
        Document::new()
            .with("name", source.prop("name"))
            .with("stock", &stock),
    )))
}

async fn move_one(
    req: &Req,
    count: Option<&Value>,
    from: Option<&Value>,
    to: Option<&Value>,
) -> Result<Option<Value>> {
    claims::claiming(
        req,
        Some(&json!([
            format!("good:{}", from.to_text()),
            format!("good:{}", to.to_text())
        ])),
        |req| {
            Box::pin(async move {
                let target = change(&req, to, count).await?;
                if count.to_number() > 50.0 {
                    return Err(Error::api(
                        format!("Too many of {}", target.prop("name").to_text()),
                        StatusCode::CONFLICT,
                    ));
                }
                Ok(Some(Value::from(
                    Document::new()
                        .with(
                            "source",
                            change(&req, from, (-count.to_number()).to_json().as_ref()).await?,
                        )
                        .with("target", &target),
                )))
            })
        },
    )
    .await
}

pub fn move_endpoint() -> Endpoint {
    Endpoint::post("/move", move_handler)
}

async fn move_handler(req: Req) -> Result<Response> {
    let body = read_json(&req).await?;
    let source = move_one(&req, body.prop("count"), body.prop("from"), body.prop("to")).await?;
    let is_open = req.transaction.is_some();
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("isOpen", is_open)
            .with("source", source.prop("source"))
            .with("target", source.prop("target")),
    )
}

pub fn move_all() -> Endpoint {
    Endpoint::post("/move-all", move_all_handler)
}

async fn move_all_handler(req: Req) -> Result<Response> {
    let moves = read_json(&req).await?;
    let source = claims::together(&req, |req| {
        let moves = &moves;
        Box::pin(async move {
            let mut done: Option<Value> = Some(json!([]));
            for one in moves.each().iter() {
                let source =
                    move_one(&req, one.prop("count"), one.prop("from"), one.prop("to")).await?;
                done.append(format!(
                    "{} {}, {} {}",
                    source.prop("source").prop("name").to_text(),
                    source.prop("source").prop("stock").to_text(),
                    source.prop("target").prop("name").to_text(),
                    source.prop("target").prop("stock").to_text()
                ));
            }
            Ok(done)
        })
    })
    .await?;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("done", source.prop("result"))
            .with("isOwn", source.prop("isOwn")),
    )
}

pub fn try_move() -> Endpoint {
    Endpoint::get("/try-move", try_move_handler)
}

async fn try_move_handler(mut req: Req) -> Result<Response> {
    let id = req.cms.db.begin_transaction().await?;
    req = req.with(|parts| parts.transaction = id.clone());
    let result = match run_async(async {
        let target = change(
            &req,
            req.query.prop("to").to_number().to_json().as_ref(),
            Some(&json!(1)),
        )
        .await?;
        let source = change(
            &req,
            req.query.prop("from").to_number().to_json().as_ref(),
            Some(&json!(-1)),
        )
        .await?;
        json_response(
            StatusCode::OK,
            &Document::new()
                .with("source", &source)
                .with("target", &target),
        )
    })
    .await
    {
        Ok(value) => Ok(value),
        Err(error) => json_response(
            StatusCode::BAD_REQUEST,
            &Document::new().with("message", &error.message),
        ),
    };
    if id.is_some() {
        roll_back_if_open(&req.cms, id.as_ref()).await?;
    }
    result
}

pub fn keys_endpoint() -> Endpoint {
    Endpoint::get("/keys", keys_handler)
}

fn keys_handler(req: Req) -> Result<Response> {
    let names = Js::split(&req.query.prop("names").defined_or("").to_text(), ",");
    let first = claims::key_of(names.prop(0))?;
    let number = big_int(req.query.prop("number").defined_or("7").to_text())?;
    let page = big_divide(number, 1000)?;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("isNegative", first < 0)
            .with("isNewest", big_add(number, 1)? >= 5000)
            .with("keys", {
                let mut items = Vec::new();
                for name in names.list().into_iter().flatten() {
                    items.push(Value::from(claims::key_of(Some(name))?.to_string()));
                }
                Value::Array(items)
            })
            .with("kind", "bigint")
            .with("page", page as f64)
            .with("rest", format!("{} of 5000", big_remainder(number, 1000)?))
            .with("short", big_text(first, 36))
            .with("square", big_power(number, 2)?.to_string())
            .with("text", if page != 0 { "later" } else { "first page" }),
    )
}
