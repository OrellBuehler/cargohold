use cargohold::{
    Endpoint, Find, LocalApi, Req, Response, Result, Where, field,
    http::StatusCode,
    js::{Js, Query, When, WithHeader, count_of, parse_int},
    json, json_response,
};

pub fn search() -> Endpoint {
    Endpoint::get("/search", search_handler)
}

async fn search_handler(req: Req) -> Result<Response> {
    let text = req.uri.query_param("q");
    if !text.is_truthy() {
        return json_response(
            StatusCode::BAD_REQUEST,
            &json!({ "message": "Nothing to search for" }),
        );
    }
    let page = req.uri.query_param("page").to_number().truthy_or(1);
    let result = req
        .cms
        .find(
            Find::new("posts")
                .limit(parse_int(req.uri.query_param("limit").defined_or("10"), 10) as i64)
                .when_some(count_of(&page), |query, own| query.page(own))
                .user(req.user.clone())
                .filter(Where::any_of([
                    field("title").like(text.to_json()),
                    field("slug").equals(text.to_json()),
                ])),
        )
        .await?;
    json_response(StatusCode::OK, &result).with_header("Cache-Control", "max-age=60")
}
