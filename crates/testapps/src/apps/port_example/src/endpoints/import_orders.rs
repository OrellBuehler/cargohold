use cargohold::{
    Create, Document, Endpoint, LocalApi, Req, Response, Result, Value, document,
    js::{
        Append, Assign, Js, Prop, commit_transaction, init_transaction, kill_transaction,
        read_json, run_async,
    },
    json, json_response,
};
use http::StatusCode;

pub fn import_orders() -> Endpoint {
    Endpoint::post("/import", import_orders_handler)
}

async fn import_orders_handler(mut req: Req) -> Result<Response> {
    if !req.user.prop("roles").includes("admin") {
        return json_response(
            StatusCode::UNAUTHORIZED,
            &json!({ "error": "Unauthorized" }),
        );
    }
    let source = read_json(&req).await?;
    let owns_transaction = init_transaction(&mut req).await?;
    match run_async(async {
        let mut ids: Option<Value> = Some(json!([]));
        for order in source.prop("orders").list().into_iter().flatten() {
            let source_2 = req
                .cms
                .create(
                    Create::new("orders", order.to_object())
                        .context(document! { "skipsSync": true })
                        .req(&req),
                )
                .await?;
            ids.append(source_2.prop("id"));
        }
        if owns_transaction {
            commit_transaction(&mut req).await?;
        }
        json_response(StatusCode::CREATED, &Document::new().with("ids", &ids))
    })
    .await
    {
        Ok(value) => Ok(value),
        Err(error) => {
            if owns_transaction {
                kill_transaction(&mut req).await?;
            }
            Err(error)
        }
    }
}
