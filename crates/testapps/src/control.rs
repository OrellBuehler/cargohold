use cargohold::{
    Body, Cms, Error, Response, Result, SerializedError, Value,
    db::{DbContext, Reset},
    handle, json, json_response,
};
use http::{Method, Request, StatusCode};

use crate::calls::call;

pub async fn control(cms: &Cms, request: Request<Body>) -> Response {
    let Some(name) = request.uri().path().strip_prefix("/__test/") else {
        return handle(cms, request).await;
    };
    let name = name.to_string();
    let method = request.method().clone();
    let result = match (&method, name.as_str()) {
        (&Method::POST, "call") => run_call(cms, request.into_body()).await,
        (&Method::POST, "reset") => reset(cms).await,
        (&Method::GET, "config") => json_response(StatusCode::OK, &cms.config),
        (&Method::POST, "config") => error(
            StatusCode::BAD_REQUEST,
            &Error::not_implemented("changing the config"),
        ),
        _ => json_response(StatusCode::NOT_FOUND, &json!({})),
    };
    result
        .or_else(|cause| error(StatusCode::INTERNAL_SERVER_ERROR, &cause))
        .unwrap_or_default()
}

fn error(status: StatusCode, error: &Error) -> Result<Response> {
    let mut body = json!({ "ok": false, "error": SerializedError::from(error) });
    if error.is("Error") {
        body["error"]["status"] = Value::Null;
    }
    json_response(status, &body)
}

async fn run_call(cms: &Cms, body: Body) -> Result<Response> {
    let body = body.collect(usize::MAX).await?;
    match call(cms, serde_json::from_slice(&body)?).await {
        Ok(result) => json_response(StatusCode::OK, &json!({ "ok": true, "result": result })),
        Err(cause) => error(StatusCode::OK, &cause),
    }
}

async fn reset(cms: &Cms) -> Result<Response> {
    cms.db.reset(&DbContext::default(), Reset).await?;
    cms.kv.clear().await?;
    json_response(StatusCode::OK, &json!({ "ok": true }))
}
