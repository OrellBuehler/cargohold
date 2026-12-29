use cargohold::{
    Document, Error, Req, Response, Result, Value,
    http::StatusCode,
    js::{Answered, Assign, Header, Js, Prop, add, empty_response, log, run_async, text_response},
    json, json_response,
};

use crate::apps::port_booking::lib::guards;

pub fn get_guarded_plain_handler(req: Req) -> Result<Response> {
    if req.user.is_none() {
        return json_response(StatusCode::FORBIDDEN, &json!({ "error": "Forbidden" }));
    }
    guards::answer(Some(&json!({ "ok": true })), None)
}

pub fn get_guarded_key_handler(req: Req) -> Result<Response> {
    let refused = guards::check_key(&req)?;
    if let Some(refused) = refused {
        return Ok(refused);
    }
    guards::answer(Some(&json!({ "ok": true })), Some(&json!(201)))
}

pub async fn get_guarded_count_handler(req: Req) -> Result<Response> {
    let refused =
        guards::check_rooms(&req, req.query.prop("max").to_number().to_json().as_ref()).await?;
    if refused.is_some() {
        log::info("Too many rooms");
        return refused.answered();
    }
    empty_response(StatusCode::NO_CONTENT)
}

pub async fn get_guarded_any_handler(req: Req) -> Result<Response> {
    let refused = match match guards::check_key(&req)? {
        Some(response) => Some(response),
        None => guards::check_rooms(&req, Some(&json!(100))).await?,
    } {
        Some(response) => Some(response),
        None => guards::check_origin(&req)?,
    };
    match refused {
        Some(response) => Ok(response),
        None => guards::answer(Some(&Value::Null), None),
    }
}

pub fn get_guarded_user_handler(req: Req) -> Result<Response> {
    let guard = guards::require_user(&req)?;
    if guard.response.is_some() {
        return guard.response.answered();
    }
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("id", guard.value.prop("user").prop("id"))
            .with("name", guard.value.prop("user").prop("name")),
    )
}

pub fn get_guarded_admin_handler(req: Req) -> Result<Response> {
    let refused = guards::check_origin(&req)?;
    let guard = guards::require_admin(&req)?;
    if let Some(refused) = refused {
        return Ok(refused);
    }
    if !guard.value.prop("ok").is_truthy() {
        return guard.response.answered();
    }
    json_response(
        StatusCode::OK,
        &Document::new().with("name", guard.value.prop("user").prop("name")),
    )
}

pub async fn post_guarded_title_handler(req: Req) -> Result<Response> {
    match run_async(async {
        let source = guards::read_title(&req).await?;
        if let Some(response) = source.response {
            return Ok(response);
        }
        if source.value.prop("data").prop("title").is("throw") {
            return Err(Error::internal("Thrown").with_name("Error"));
        }
        json_response(StatusCode::OK, &source.value.prop("data"))
    })
    .await
    {
        Ok(value) => Ok(value),
        Err(error) => json_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            &Document::new().with("error", &error.message),
        ),
    }
}

pub async fn get_guarded_rooms_id_handler(req: Req) -> Result<Response> {
    let found = guards::room_or_response(&req).await?;
    if found.response.is_some() {
        return found.response.answered();
    }
    json_response(
        StatusCode::OK,
        &Document::new()
            .with(
                "name",
                found.value.prop("room").prop("name").to_text().upper_case(),
            )
            .with("room", found.value.prop("room")),
    )
}

pub fn get_guarded_name_handler(req: Req) -> Result<Response> {
    let source = guards::first_name(&req)?;
    if let Some(response) = source.response {
        return Ok(response);
    }
    json_response(
        StatusCode::OK,
        &Document::new().with("name", source.value.prop(0)),
    )
}

pub fn get_guarded_sizes_handler(req: Req) -> Result<Response> {
    let mut total: Option<Value> = Some(json!(0));
    for value in Js::split(&req.query.prop("values").defined_or("").to_text(), ",")
        .each()
        .iter()
    {
        let found = guards::sized(Some(value))?;
        if found.value.prop("kind").is("bad") {
            return found.response.answered();
        }
        total = Some(add(&total, found.value.prop("size")));
    }
    json_response(StatusCode::OK, &Document::new().with("total", &total))
}

pub fn get_guarded_headers_handler(req: Req) -> Result<Response> {
    let mut response = if req.query.prop("text").is_truthy() {
        text_response(StatusCode::OK, "text")?
    } else {
        json_response(StatusCode::OK, &json!({ "ok": true }))?
    };
    if response.status().is_success() && response.status().as_u16() == 200 {
        response.headers_mut().set_header("X-Checked", "first")?;
    }
    guards::no_store(response)
}

pub fn get_guarded_redirect_handler(req: Req) -> Result<Response> {
    if req.query.prop("to").is_truthy() {
        guards::redirect_to(Some(&Value::from(req.query.prop("to").to_text())), None)
    } else {
        guards::redirect_to(Some(&Value::from("/")), Some(&json!(301)))
    }
}

pub async fn get_guarded_work_handler(req: Req) -> Result<Response> {
    guards::with_user(&req, |user| {
        Box::pin(async move {
            if user.prop("name").is("Ada") {
                return json_response(StatusCode::IM_A_TEAPOT, &json!({ "error": "Not for Ada" }));
            }
            json_response(StatusCode::OK, &Document::new().with("id", user.prop("id")))
        })
    })
    .await
}
