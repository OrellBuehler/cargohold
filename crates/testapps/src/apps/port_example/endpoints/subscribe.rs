use cargohold::{
    Create, Document, Endpoint, Error, LocalApi, Req, Response, Result,
    http::StatusCode,
    js::{Assign, Fetch, Header, Js, Prop, fetch, pattern, search_params},
    json, json_response, read_data,
};

pub fn subscribe() -> Endpoint {
    Endpoint::post("/subscribe", subscribe_handler)
}

async fn subscribe_handler(mut req: Req) -> Result<Response> {
    req = read_data(&req).await?;
    if !req.data.prop("email").is_truthy()
        || !pattern!(r"^[^@\s]+@[^@\s]+$").test(req.data.prop("email"))
    {
        return json_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!({ "errors": [{ "message": "This is no email address" }] }),
        );
    }
    let answer = fetch(
        Fetch::new("https://news.example.com/subscribe")
            .form(&search_params(
                Document::new()
                    .with("email", req.data.prop("email"))
                    .with("source", req.headers.cookie("source").truthy_or("web")),
            ))
            .method("POST"),
    )
    .await?;
    let result = answer.json()?;
    if answer.status >= 400 {
        return Err(Error::api(
            result
                .prop("message")
                .truthy_or("The newsletter did not answer")
                .to_text(),
            StatusCode::BAD_GATEWAY,
        ));
    }
    let customer = req
        .cms
        .create(
            Create::new(
                "customers",
                Document::new()
                    .with("name", req.data.prop("name"))
                    .with("email", req.data.prop("email")),
            )
            .req(&req),
        )
        .await?;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("customer", &customer)
            .with("result", &result),
    )
}
