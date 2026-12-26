use std::sync::Arc;

use cargohold_auth::can_access_admin;
use cargohold_contracts::{DocumentExt, Error, Req, Response, Result, Value, json, json_response};
use cargohold_js::read_text;
use http::StatusCode;

use super::{Stripe, StripeOptions, StripeRest};

pub(super) async fn call(options: Arc<StripeOptions>, req: Req) -> Result<Response> {
    let (status, body) = match answer(&options, &req).await {
        Ok(answer) => answer,
        Err(error) => {
            tracing::error!(
                "An unexpected error occurred in the Stripe plugin REST handler. {error}"
            );
            message(StatusCode::INTERNAL_SERVER_ERROR, "Internal server error")
        }
    };
    json_response(status, &body)
}

fn message(status: StatusCode, message: &str) -> (StatusCode, Value) {
    (status, json!({ "message": message }))
}

async fn answer(options: &StripeOptions, req: &Req) -> Result<(StatusCode, Value)> {
    let body = read_text(req).await?;
    let data: Value = match body.is_empty() {
        true => json!({}),
        false => serde_json::from_str(&body)?,
    };
    let Some(rest) = options.rest.as_ref().filter(|_| req.user.is_some()) else {
        return Ok(message(StatusCode::UNAUTHORIZED, "Unauthorized"));
    };
    if !has_access(rest, req).await? {
        return Ok(message(StatusCode::FORBIDDEN, "Forbidden"));
    }
    let invalid = || message(StatusCode::BAD_REQUEST, "Invalid request");
    let data = data.as_object().cloned().unwrap_or_default();
    let method = data.text("stripeMethod").unwrap_or_default();
    let (true, Some(Value::Array(args))) = (
        rest.allowed_methods.iter().any(|allowed| allowed == method),
        data.get("stripeArgs"),
    ) else {
        return Ok(invalid());
    };
    if !Stripe::has_method(method) {
        return Err(Error::internal(format!(
            "The provided Stripe method of '{method}' is not a part of the Stripe API."
        )));
    }
    Ok(match options.stripe().call(method, args.clone()).await {
        Ok(data) => (StatusCode::OK, json!({ "data": data, "status": 200 })),
        Err(error) => {
            let message = format!("A Stripe API error has occurred: {error}");
            let body = json!({ "message": message, "status": 404 });
            (StatusCode::NOT_FOUND, body)
        }
    })
}

async fn has_access(rest: &StripeRest, req: &Req) -> Result<bool> {
    match &rest.access {
        Some(access) => access.call(req.clone()).await,
        None => match can_access_admin(req).await {
            Err(error) if error.status == StatusCode::UNAUTHORIZED => Ok(false),
            result => result.map(|()| true),
        },
    }
}
