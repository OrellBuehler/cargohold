use cargohold::{
    Document, Error, Find, LocalApi, Req, Response, Result, Value, field,
    http::StatusCode,
    js::{
        Assign, Class, Js, Prop, Query, When, ZodError, count_of, from_entries, get_full_year,
        iso_date, read_json, run_async, status_code, text_response, time_of, valid_iso_date,
        without,
    },
    json_response,
};

use crate::apps::port_booking::{env as app_env, lib::schemas};

pub async fn post_request_handler(req: Req) -> Result<Response> {
    let parsed = schemas::request_schema().safe_parse(read_json(&req).await?);
    if !parsed.success {
        return json_response(
            StatusCode::BAD_REQUEST,
            &Document::new().with("errors", parsed.error.flatten_error().prop("fieldErrors")),
        );
    }
    json_response(
        StatusCode::CREATED,
        &Document::new()
            .with("email", parsed.data.prop("email"))
            .with(
                "known",
                app_env::env()
                    .prop("TOPICS")
                    .includes(parsed.data.prop("topic")),
            )
            .with("length", parsed.data.prop("message").length())
            .with("name", parsed.data.prop("name"))
            .with("phone", parsed.data.prop("phone").truthy_or(Value::Null)),
    )
}

pub async fn post_stay_handler(req: Req) -> Result<Response> {
    match run_async(async {
        let source = schemas::stay_schema().parse(read_json(&req).await?)?;
        let rest = without(&source, &["from", "guests", "to"]);
        if source
            .prop("guests")
            .is_above(app_env::env().prop("MAX_GUESTS"))
        {
            return Err(Error::internal(format!(
                "Only {} are allowed",
                app_env::env().prop("MAX_GUESTS").to_text()
            ))
            .with_name("TooMany"));
        }
        let nights =
            ((time_of(source.prop("to")) - time_of(source.prop("from"))) / 86400000.0).ceil();
        if nights > 30.0 {
            return Err(Error::api("Too long", StatusCode::PAYLOAD_TOO_LARGE)
                .with_data(Document::new().with("nights", nights)));
        }
        json_response(
            StatusCode::OK,
            &Document::new()
                .with_all(&rest)
                .with("from", valid_iso_date(time_of(source.prop("from")))?)
                .with("nights", nights)
                .with("to", iso_date(time_of(source.prop("to"))))
                .with("year", get_full_year(time_of(source.prop("to")))),
        )
    })
    .await
    {
        Ok(value) => Ok(value),
        Err(error) => {
            if error.is("ZodError") {
                return json_response(
                    StatusCode::BAD_REQUEST,
                    &Document::new()
                        .with(
                            "details",
                            error.issues().list().map(|items| {
                                items
                                    .iter()
                                    .map(|issue| {
                                        Some(Value::from(
                                            Document::new()
                                                .with("field", issue.prop("path").join("."))
                                                .with("message", issue.prop("message")),
                                        ))
                                    })
                                    .collect::<Value>()
                            }),
                        )
                        .with("error", "Wrong input"),
                );
            }
            if error.is_api_error(&["TooMany"]) {
                return json_response(
                    status_code(error.status.as_u16())?,
                    &Document::new()
                        .with("data", error.data.as_ref())
                        .with("error", &error.message),
                );
            }
            return json_response(
                StatusCode::CONFLICT,
                &Document::new()
                    .with("error", &error.message)
                    .with("name", error.name.to_string()),
            );
        }
    }
}

pub async fn post_code_handler(req: Req) -> Result<Response> {
    let source = run_async(async {
        let body = match run_async(async { Ok(Some(read_json(&req).await?)) }).await {
            Ok(value) => value,
            Err(_) => Some(Value::Null),
        };
        let result = schemas::code_schema().safe_parse(&body);
        if !result.success {
            return Err(
                Error::api("Wrong request", StatusCode::UNPROCESSABLE_ENTITY).with_data(
                    result
                        .error
                        .flatten_error()
                        .prop("fieldErrors")
                        .cloned()
                        .unwrap_or_default(),
                ),
            );
        }
        Ok(result.data)
    })
    .await?;
    json_response(
        StatusCode::OK,
        &Document::new().with("code", source.prop("code").upper_case()),
    )
}

pub async fn post_menu_handler(req: Req) -> Result<Response> {
    let result = schemas::item_schema().safe_parse(read_json(&req).await?);
    if result.success {
        json_response(StatusCode::OK, &result.data)
    } else {
        json_response(
            StatusCode::BAD_REQUEST,
            &Document::new()
                .with(
                    "errors",
                    result.error.issues().list().map(|items| {
                        items
                            .iter()
                            .map(|issue| {
                                Some(Value::from(
                                    Document::new()
                                        .with("field", issue.prop("path").join("."))
                                        .with("message", issue.prop("message")),
                                ))
                            })
                            .collect::<Value>()
                    }),
                )
                .with("tree", result.error.treeify_error()),
        )
    }
}

pub async fn get_find_handler(req: Req) -> Result<Response> {
    let query = schemas::search_schema().safe_parse(from_entries(req.uri.params().entries()));
    if !query.success {
        return text_response(StatusCode::BAD_REQUEST, query.error.prettify_error());
    }
    let found = req
        .cms
        .find(
            Find::new("rooms")
                .when_some(count_of(query.data.prop("limit")), |query, own| {
                    query.limit(own)
                })
                .locale(req.locale.to_text().as_str())
                .override_access(true)
                .when_some(count_of(query.data.prop("page")), |query, own| {
                    query.page(own)
                })
                .when_some(query.data.prop("sort").string(), |query, own| {
                    query.sort(own.as_str())
                })
                .filter(field("name").like(query.data.prop("q").cloned())),
        )
        .await?;
    json_response(
        StatusCode::OK,
        &Document::new()
            .with("limit", found.info.limit)
            .with(
                "names",
                found
                    .docs
                    .iter()
                    .map(|room| room.prop("name").cloned())
                    .collect::<Value>(),
            )
            .with("page", found.info.page),
    )
}
