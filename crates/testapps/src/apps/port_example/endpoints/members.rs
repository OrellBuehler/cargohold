use cargohold::{
    Document, Endpoint, FindById, ForgotPassword, LocalApi, Req, Response, Result, Value,
    http::StatusCode,
    js::{Assign, Js, Prop, from_entries, read_json, run_async, without},
    json, json_response,
};

pub fn invite_member() -> Endpoint {
    Endpoint::post("/invite", invite_member_handler)
}

async fn invite_member_handler(req: Req) -> Result<Response> {
    match run_async(async {
        let source = read_json(&req).await?;
        let token = req
            .cms
            .forgot_password(
                ForgotPassword::new("users", Document::new().with("email", source.prop("email")))
                    .disable_email(true)
                    .req(&req),
            )
            .await?;
        json_response(StatusCode::OK, &Document::new().with("token", &token))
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

pub fn show_member() -> Endpoint {
    Endpoint::get("/members/:id", show_member_handler)
}

async fn show_member_handler(req: Req) -> Result<Response> {
    let user = match run_async(async {
        Ok(req
            .cms
            .find_by_id(FindById::new("users", req.route_params.prop("id").to_id()))
            .await?
            .to_json())
    })
    .await
    {
        Ok(value) => value,
        Err(_) => Some(Value::Null),
    };
    if !user.is_truthy() {
        return json_response(StatusCode::NOT_FOUND, &json!({ "error": "No such member" }));
    }
    let mut member = without(&user, &["email"]);
    let projects = from_entries(user.prop("projects").list().map(|items| {
        items
            .iter()
            .map(|project| {
                Some(json!([
                    project.prop("id").cloned(),
                    project.prop("title").cloned()
                ]))
            })
            .collect::<Value>()
    }));
    member.assign("knownAs", user.prop("email").split("@").prop(0));
    member.assign("projects", &projects);
    json_response(StatusCode::OK, &member)
}
