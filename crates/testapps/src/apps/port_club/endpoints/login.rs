use std::env;

use cargohold::{
    Create, Document, EmailMessage, Endpoint, Error, Find, LocalApi, Req, Response, Result,
    UpdateById, Value, Where, document, field,
    http::{HeaderMap, StatusCode},
    js::{
        Assign, Fetch, Header, Js, Prop, Url, WithHeader, addresses, create_auth_token,
        empty_response, expired_payload_cookie, fetch, iso_date, log, now_ms, pattern,
        payload_cookie, payload_secret, random_bytes, read_json, search_params, sha256_hex,
        text_of, time_of,
    },
    json, json_response, now_iso,
};

use crate::apps::port_club::lib::tokens;

pub fn start_o_auth() -> Endpoint {
    Endpoint::get("/oauth/start", start_o_auth_handler)
}

fn start_o_auth_handler(req: Req) -> Result<Response> {
    let state = tokens::sign_2(
        Some(&Value::from(text_of(&random_bytes(32), "base64url"))),
        Some(&Value::from(payload_secret(&req.cms))),
    );
    let mut url = Url::new("https://login.example.com/oauth/authorize")?;
    url.set_param("client_id", env::var("OAUTH_CLIENT_ID").ok().truthy_or(""));
    url.set_param(
        "redirect_uri",
        format!(
            "{}/api/users/oauth/callback",
            env::var("SERVER_URL").ok().to_text()
        ),
    );
    url.set_param("response_type", "code");
    url.set_param("scope", "openid email profile");
    url.set_param("state", &state);
    empty_response(StatusCode::FOUND)
        .with_header("Location", url.to_string())
        .with_header(
            "Set-Cookie",
            format!(
                "oauth-state={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=600",
                state.to_text()
            ),
        )
}

pub fn finish_o_auth() -> Endpoint {
    Endpoint::get("/oauth/callback", finish_o_auth_handler)
}

async fn finish_o_auth_handler(req: Req) -> Result<Response> {
    if !req.query.prop("code").is_truthy()
        || !req.query.prop("state").is_truthy()
        || !tokens::unsign(
            req.query.prop("state"),
            Some(&Value::from(payload_secret(&req.cms))),
        )
        .is_truthy()
    {
        return Err(Error::api(
            "This login is not valid any more.",
            StatusCode::BAD_REQUEST,
        ));
    }
    let response = fetch(
        Fetch::new("https://login.example.com/oauth/token")
            .form(&search_params(
                Document::new()
                    .with("client_id", env::var("OAUTH_CLIENT_ID").ok().truthy_or(""))
                    .with(
                        "client_secret",
                        env::var("OAUTH_CLIENT_SECRET").ok().truthy_or(""),
                    )
                    .with("code", req.query.prop("code"))
                    .with("grant_type", "authorization_code")
                    .with(
                        "redirect_uri",
                        format!(
                            "{}/api/users/oauth/callback",
                            env::var("SERVER_URL").ok().to_text()
                        ),
                    ),
            ))
            .set("Content-Type", "application/x-www-form-urlencoded")
            .method("POST"),
    )
    .await?;
    if !response.is_ok() {
        log::error(format!("Login failed: {}", response.text()));
        return Err(Error::api(
            "The login provider did not answer.",
            StatusCode::BAD_GATEWAY,
        ));
    }
    let source = response.json()?;
    let profile = {
        let answer = fetch(Fetch::new("https://login.example.com/userinfo").set(
            "Authorization",
            format!("Bearer {}", source.prop("access_token").to_text()),
        ))
        .await?;
        answer.json()?
    };
    if !profile.prop("email_verified").is_truthy() {
        return Err(Error::api(
            "Confirm your email address first.",
            StatusCode::FORBIDDEN,
        ));
    }
    let source_2 = req
        .cms
        .find(
            Find::new("users")
                .depth(0)
                .limit(1)
                .req(&req)
                .filter(field("email").equals(profile.prop("email").lower_case().to_json()))
                .override_access(true),
        )
        .await?;
    let user = match source_2.docs.first().to_json() {
        value if !value.is_nullish() => value,
        _ => Some(Value::from(
            req.cms
                .create(
                    Create::new(
                        "users",
                        Document::new()
                            .with("email", profile.prop("email").lower_case())
                            .with("firstName", profile.prop("given_name"))
                            .with("lastName", profile.prop("family_name"))
                            .with("password", text_of(&random_bytes(32), "base64url"))
                            .with("rank", "guest"),
                    )
                    .req(&req)
                    .override_access(true),
                )
                .await?,
        )),
    };
    let collection = req.cms.config.collection("users");
    let source_3 = create_auth_token(
        &req,
        collection,
        Document::new().with("email", user.prop("email")).with(
            "user",
            Document::new().with_all(&user).with("collection", "users"),
        ),
    )
    .await?;
    let cookie = payload_cookie(&req.cms, collection, source_3.prop("token"))?;
    empty_response(StatusCode::FOUND)
        .with_header("Location", "/admin")
        .with_header("Set-Cookie", &cookie)
}

pub fn request_link() -> Endpoint {
    Endpoint::post("/link", request_link_handler)
}

async fn request_link_handler(req: Req) -> Result<Response> {
    let source = read_json(&req).await?.defined_or(json!({}));
    if source.prop("email").type_of() != "string"
        || !pattern!(r"^\S+@\S+$").test(source.prop("email"))
    {
        return json_response(
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!({ "error": "Enter an email address." }),
        );
    }
    let source_2 = req
        .cms
        .find(
            Find::new("users")
                .limit(1)
                .filter(field("email").equals(source.prop("email").lower_case().to_json()))
                .override_access(true),
        )
        .await?;
    if !source_2.docs.is_empty() {
        let token = text_of(&random_bytes(32), "base64url");
        req.cms
            .update_by_id(
                UpdateById::new(
                    "users",
                    source_2.docs.first().prop("id").to_id(),
                    Document::new()
                        .with(
                            "linkExpires",
                            iso_date(time_of(now_ms() + ((15.0 * 60.0) * 1000.0))),
                        )
                        .with("linkHash", sha256_hex(&token)),
                )
                .override_access(true),
            )
            .await?;
        req.cms
            .send_email(
                EmailMessage::default()
                    .subject("Your login link")
                    .text(format!(
                        "Open this link in the next 15 minutes:\n\n{}/api/users/link/{}",
                        env::var("SERVER_URL").ok().to_text(),
                        token
                    ))
                    .to(addresses(source_2.docs.first().prop("email"))),
            )
            .await?;
    }
    json_response(
        StatusCode::OK,
        &json!({ "message": "If this address is known, a link is on its way." }),
    )
}

pub fn use_link() -> Endpoint {
    Endpoint::get("/link/:token", use_link_handler)
}

async fn use_link_handler(req: Req) -> Result<Response> {
    let source = req
        .cms
        .find(
            Find::new("users")
                .depth(0)
                .limit(1)
                .show_hidden_fields(true)
                .filter(Where::all_of([
                    field("linkHash").equals(sha256_hex(req.route_params.prop("token"))),
                    field("linkExpires").greater_than(now_iso()),
                ]))
                .override_access(true),
        )
        .await?;
    let user = source.docs.first();
    if user.is_none() {
        return empty_response(StatusCode::FOUND).with_header(
            "Location",
            format!(
                "{}/login?error=expired",
                env::var("SERVER_URL").ok().to_text()
            ),
        );
    }
    req.cms
        .update_by_id(
            UpdateById::new(
                "users",
                user.prop("id").to_id(),
                document! { "linkExpires": null, "linkHash": null },
            )
            .override_access(true),
        )
        .await?;
    let user_2 = Document::new()
        .with_all(user)
        .with("linkExpires", Value::Null)
        .with("linkHash", Value::Null);
    let collection = req.cms.config.collection("users");
    let source_2 = create_auth_token(
        &req,
        collection,
        Document::new()
            .with("email", user_2.prop("email"))
            .with("user", user_2.with("collection", "users")),
    )
    .await?;
    let cookie = payload_cookie(&req.cms, collection, source_2.prop("token"))?;
    empty_response(StatusCode::FOUND)
        .with_header("Location", "/")
        .with_header("Set-Cookie", &cookie)
}

pub fn leave() -> Endpoint {
    Endpoint::post("/leave", leave_handler)
}

async fn leave_handler(req: Req) -> Result<Response> {
    if req.user.is_none() {
        return json_response(
            StatusCode::UNAUTHORIZED,
            &json!({ "error": "Not logged in" }),
        );
    }
    req.cms
        .update_by_id(
            UpdateById::new(
                "users",
                req.user.prop("id").to_id(),
                document! { "sessions": [] },
            )
            .override_access(true),
        )
        .await?;
    let cookie = expired_payload_cookie(&req.cms, req.cms.config.collection("users"))?;
    let mut headers = HeaderMap::new();
    headers.add_header("Set-Cookie", &cookie)?;
    headers.set_header("Clear-Site-Data", "\"cookies\"")?;
    json_response(StatusCode::OK, &json!({ "message": "Good bye" })).with_headers(&headers)
}
