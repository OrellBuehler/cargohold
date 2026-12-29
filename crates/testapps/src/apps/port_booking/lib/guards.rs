use cargohold::{
    BoxFuture, Count, Document, FindById, LocalApi, Req, Response, Result, Value,
    http::{HeaderMap, StatusCode},
    js::{
        Answer, Answered, Assign, Header, Js, Prop, WithHeader, empty_response, read_json,
        run_async, status_code, stringify, text_response,
    },
    json, json_response,
};

pub fn answer(data: Option<&Value>, status: Option<&Value>) -> Result<Response> {
    let status = status.defined_or(200);
    text_response(status_code(&status)?, stringify(data))
        .with_header("Content-Type", "application/json")
        .with_header("Cache-Control", "no-store")
}

pub fn check_key(req_2: &Req) -> Result<Option<Response>> {
    if !req_2.headers.header("x-key").is("wrong") {
        return Ok(None);
    }
    Ok(Some(
        json_response(
            StatusCode::TOO_MANY_REQUESTS,
            &json!({ "error": "Wrong key" }),
        )
        .with_header("Retry-After", "3".to_string())?,
    ))
}

pub fn check_origin(req_2: &Req) -> Result<Option<Response>> {
    let origin = req_2.headers.header("x-origin");
    if origin.is_truthy() && !origin.is("https://example.com") {
        return Ok(Some(json_response(
            StatusCode::FORBIDDEN,
            &Document::new()
                .with("error", "Wrong origin")
                .with("origin", origin),
        )?));
    }
    Ok(None)
}

pub async fn check_rooms(req_2: &Req, max: Option<&Value>) -> Result<Option<Response>> {
    let source = req_2
        .cms
        .count(Count::new("rooms").override_access(true).req(req_2))
        .await?;
    if (source.total_docs as f64) <= max.to_number() {
        return Ok(None);
    }
    Ok(Some(
        text_response(
            StatusCode::TOO_MANY_REQUESTS,
            format!("More than {}", max.to_text()),
        )
        .with_header("X-Checked", max.to_text())?,
    ))
}

pub fn require_user(req_2: &Req) -> Result<Answer> {
    if req_2.user.is_none() {
        return Ok(Answer::of(json!({ "ok": false })).and(json_response(
            StatusCode::UNAUTHORIZED,
            &json!({ "error": "Log in first" }),
        )?));
    }
    Ok(Answer::of(Value::from(
        Document::new().with("ok", true).with("user", &req_2.user),
    )))
}

pub fn require_admin(req_2: &Req) -> Result<Answer> {
    let guard = require_user(req_2)?;
    if !guard.value.prop("ok").is_truthy() {
        return Ok(guard);
    }
    if !guard.value.prop("user").prop("roles").includes("admin") {
        return Ok(Answer::of(json!({ "ok": false })).and(json_response(
            StatusCode::FORBIDDEN,
            &Document::new().with(
                "error",
                format!(
                    "Not for {}",
                    guard.value.prop("user").prop("name").to_text()
                ),
            ),
        )?));
    }
    Ok(guard)
}

pub async fn read_title(req_2: &Req) -> Result<Answer> {
    match run_async(async {
        let data = read_json(req_2).await?;
        if !data.is_truthy() || data.prop("title").type_of() != "string" {
            return Ok(Answer::of(json!({})).and(json_response(
                StatusCode::UNPROCESSABLE_ENTITY,
                &json!({ "error": "No title" }),
            )?));
        }
        Ok(Answer::of(Value::from(Document::new().with(
            "data",
            Document::new().with("title", data.prop("title").trimmed()),
        ))))
    })
    .await
    {
        Ok(value) => Ok(value),
        Err(_) => Ok(Answer::of(json!({})).and(json_response(
            StatusCode::BAD_REQUEST,
            &json!({ "error": "No JSON" }),
        )?)),
    }
}

pub async fn room_or_response(req_2: &Req) -> Result<Answer> {
    let id = req_2.route_params.prop("id").to_number();
    if !id.is_whole() {
        return Ok(Answer::default().and(text_response(StatusCode::BAD_REQUEST, "Wrong ID")?));
    }
    let room = req_2
        .cms
        .find_by_id(
            FindById::new("rooms", id.to_id())
                .disable_errors(true)
                .override_access(true)
                .req(req_2),
        )
        .await?;
    if room.is_none() {
        return Ok(Answer::default().and(empty_response(StatusCode::NOT_FOUND)?));
    }
    Ok(Answer::of(Value::from(
        Document::new().with(
            "room",
            Document::new()
                .with("id", room.prop("id"))
                .with("name", room.prop("name")),
        ),
    )))
}

pub fn first_name(req_2: &Req) -> Result<Answer> {
    let name = req_2.headers.header("x-name");
    if !name.is_truthy() {
        return Ok(Answer::of(json!([null, null])).and(json_response(
            StatusCode::BAD_REQUEST,
            &json!({ "error": "No name" }),
        )?));
    }
    Ok(Answer::of(json!([
        Js::split(&name, " ").prop(0).cloned(),
        null
    ])))
}

pub fn sized(value: Option<&Value>) -> Result<Answer> {
    if value.is("") {
        Ok(Answer::of(json!({ "kind": "bad" }))
            .and(text_response(StatusCode::BAD_REQUEST, "Empty")?))
    } else if value.is("x") {
        Ok(Answer::of(json!({ "kind": "bad" })).and(text_response(StatusCode::CONFLICT, "x")?))
    } else {
        Ok(Answer::of(Value::from(
            Document::new()
                .with("kind", "good")
                .with("size", value.length()),
        )))
    }
}

pub fn no_store(mut response: Response) -> Result<Response> {
    response
        .headers_mut()
        .set_header("Cache-Control", "no-store, private")?;
    response.headers_mut().add_header("X-Checked", "yes")?;
    Ok(response)
}

pub fn redirect_to(path: Option<&Value>, status: Option<&Value>) -> Result<Response> {
    let status = status.defined_or(302);
    let mut headers = HeaderMap::new();
    headers.set_header("Location", format!("https://example.com{}", path.to_text()))?;
    empty_response(status_code(&status)?).with_headers(&headers)
}

pub fn chosen(req_2: &Req) -> Result<Response> {
    let mut response: Response = answer(Some(&json!({ "is": "first" })), None)?;
    if req_2.query.prop("second").is_truthy() {
        response = answer(Some(&json!({ "is": "second" })), Some(&json!(202)))?;
    }
    Ok(response)
}

pub async fn with_user<'f>(
    req_2: &Req,
    work: impl Fn(Option<Value>) -> BoxFuture<'f, Result<Response>> + Send + Sync,
) -> Result<Response> {
    let guard = require_user(req_2)?;
    if !guard.value.prop("ok").is_truthy() {
        return guard.response.answered();
    }
    work(guard.value.prop("user").cloned()).await
}
