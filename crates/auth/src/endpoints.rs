use cargohold_contracts::{
    Auth, Document, DocumentExt, Endpoint, Error, ForgotPassword, HasFirstUser, Id, IdType, Login,
    LoginResult, Logout, Me, Permission, Refresh, RegisterFirstUser, Req, ResetPassword, Response,
    Result, SanitizedCollection, Unlock, Value, VerifyEmail, document, json, json_response,
};
use cargohold_http::read_data;
use http::{
    HeaderValue, StatusCode,
    header::{CACHE_CONTROL, SET_COOKIE},
};
use serde::Serialize;

use crate::{
    api_key::find_api_key,
    cookies::{expired_cookie, token_cookie},
    extract::extract_token,
    login::hide_tokens,
    user::{Collection, auth_of},
};

pub fn root_endpoints() -> Vec<Endpoint> {
    vec![Endpoint::get("/access", access)]
}

pub fn endpoints(auth: &Auth) -> Vec<Endpoint> {
    let mut endpoints = vec![
        Endpoint::post("/forgot-password", forgot_password),
        Endpoint::get("/init", init),
        Endpoint::post("/login", login),
        Endpoint::post("/logout", logout),
        Endpoint::get("/me", me),
        Endpoint::post("/refresh-token", refresh),
        Endpoint::post("/first-register", register_first_user),
        Endpoint::post("/reset-password", reset_password),
        Endpoint::post("/unlock", unlock),
        Endpoint::post("/verify/:id", verify_email),
    ];
    if auth.use_api_key.get().is_some_and(|keys| keys.reveal) {
        endpoints.push(Endpoint::post("/:id/api-key/reveal", reveal_api_key));
    }
    endpoints
}

fn collection_of(req: &Req) -> Result<Collection> {
    let slug = req.route_params.text("collection").unwrap_or_default();
    req.cms.collection(slug).cloned()
}

fn data_of(req: &Req) -> Document {
    let data = req.data.as_ref().and_then(|data| data.as_object());
    data.cloned().unwrap_or_default()
}

fn texts(data: &Document, names: &[&str]) -> Document {
    names
        .iter()
        .map(|name| {
            let text = data.text(name).unwrap_or_default();
            ((*name).into(), text.into())
        })
        .collect()
}

fn names(collection: &SanitizedCollection, data: &Document) -> Document {
    let with_username = collection.auth.get().map(|auth| &auth.login_with_username);
    if with_username.is_some_and(|options| options.is_enabled()) {
        texts(data, &["email", "username"])
    } else {
        texts(data, &["email"])
    }
}

fn login_data(collection: &SanitizedCollection, data: &Document) -> Document {
    let mut login = names(collection, data);
    login.extend(texts(data, &["password"]));
    login
}

fn number(req: &Req, name: &str) -> Option<i64> {
    let number: f64 = req.query.text(name)?.trim().parse().ok()?;
    number.is_finite().then_some(number as i64)
}

fn with_message(message: String, result: &impl Serialize) -> Result<Value> {
    let mut body = document! { "message": message };
    if let Value::Object(result) = serde_json::to_value(result)? {
        body.extend(result);
    }
    Ok(body.into())
}

fn answer(body: &Value, cookie: Option<HeaderValue>) -> Result<Response> {
    let mut response = json_response(StatusCode::OK, body)?;
    if let Some(cookie) = cookie {
        response.headers_mut().insert(SET_COOKIE, cookie);
    }
    Ok(response)
}

fn login_cookie(
    req: &Req,
    collection: &SanitizedCollection,
    result: &LoginResult,
) -> Result<HeaderValue> {
    let token = result.token.as_deref().unwrap_or_default();
    token_cookie(&req.cms.config, collection, token)
}

async fn access(req: Req) -> Result<Response> {
    let auth = &req.cms.operations.auth;
    let permissions = auth.permissions(req.clone(), Permission::new()).await?;
    json_response(StatusCode::OK, &permissions)
}

async fn init(req: Req) -> Result<Response> {
    let args = HasFirstUser::new(collection_of(&req)?.slug.as_str());
    let auth = &req.cms.operations.auth;
    let initialized = auth.has_first_user(req.clone(), args).await?;
    json_response(StatusCode::OK, &json!({ "initialized": initialized }))
}

async fn login(req: Req) -> Result<Response> {
    let req = read_data(&req).await?;
    let collection = collection_of(&req)?;
    let data = login_data(&collection, &data_of(&req));
    let args = Login {
        depth: number(&req, "depth"),
        ..Login::new(collection.slug.as_str(), data)
    };
    let mut result = req.cms.operations.auth.login(req.clone(), args).await?;
    let cookie = login_cookie(&req, &collection, &result)?;
    hide_tokens(&collection, &mut result);
    let body = with_message(req.t("authentication:passed"), &result)?;
    answer(&body, Some(cookie))
}

async fn logout(req: Req) -> Result<Response> {
    let collection = collection_of(&req)?;
    let args = Logout {
        all_sessions: req.query.text("allSessions") == Some("true"),
        ..Logout::new(collection.slug.as_str())
    };
    if !req.cms.operations.auth.logout(req.clone(), args).await? {
        let message = req.t("error:logoutFailed");
        return json_response(StatusCode::BAD_REQUEST, &json!({ "message": message }));
    }
    let cookie = expired_cookie(&req.cms.config, &collection)?;
    let message = req.t("authentication:logoutSuccessful");
    answer(&json!({ "message": message }), Some(cookie))
}

async fn me(req: Req) -> Result<Response> {
    let collection = collection_of(&req)?;
    for name in ["joins", "populate", "select"] {
        if req.query.contains_key(name) {
            return Err(Error::not_implemented(&format!(
                "{name} for the current user"
            )));
        }
    }
    let args = Me {
        current_token: extract_token(&req),
        depth: number(&req, "depth"),
        draft: req.query.text("draft") == Some("true"),
        ..Me::new(collection.slug.as_str())
    };
    let mut result = req.cms.operations.auth.me(req.clone(), args).await?;
    if auth_of(&collection)?.remove_token_from_responses {
        result.token = None;
    }
    let mut body = with_message(String::new(), &result)?;
    body["message"] = req.t("authentication:account").into();
    answer(&body, None)
}

async fn refresh(req: Req) -> Result<Response> {
    let req = read_data(&req).await?;
    let collection = collection_of(&req)?;
    let args = Refresh {
        refresh_token: data_of(&req).text("refreshToken").map(Into::into),
        ..Refresh::new(collection.slug.as_str())
    };
    let result = req.cms.operations.auth.refresh(req.clone(), args).await?;
    let cookie = if result.set_cookie {
        let token = &result.refreshed_token;
        Some(token_cookie(&req.cms.config, &collection, token)?)
    } else {
        None
    };
    let message = req.t("authentication:tokenRefreshSuccessful");
    let mut body = with_message(message, &result)?;
    if auth_of(&collection)?.remove_token_from_responses
        && let Some(body) = body.as_object_mut()
    {
        body.retain(|name, _| name != "refreshedToken" && name != "refreshToken");
    }
    answer(&body, cookie)
}

async fn register_first_user(req: Req) -> Result<Response> {
    let req = read_data(&req).await?;
    let collection = collection_of(&req)?;
    let mut data = data_of(&req);
    data.extend(login_data(&collection, &data));
    let args = RegisterFirstUser::new(collection.slug.as_str(), data);
    let auth = &req.cms.operations.auth;
    let result = auth.register_first_user(req.clone(), args).await?;
    let cookie = login_cookie(&req, &collection, &result)?;
    let message = req.t("authentication:successfullyRegisteredFirstUser");
    answer(&with_message(message, &result)?, Some(cookie))
}

async fn forgot_password(req: Req) -> Result<Response> {
    let req = read_data(&req).await?;
    let collection = collection_of(&req)?;
    let data = names(&collection, &data_of(&req));
    let args = ForgotPassword::new(collection.slug.as_str(), data);
    let auth = &req.cms.operations.auth;
    auth.forgot_password(req.clone(), args).await?;
    answer(&json!({ "message": req.t("general:success") }), None)
}

async fn reset_password(req: Req) -> Result<Response> {
    let req = read_data(&req).await?;
    let collection = collection_of(&req)?;
    let args = ResetPassword {
        depth: number(&req, "depth"),
        ..ResetPassword::new(
            collection.slug.as_str(),
            texts(&data_of(&req), &["password", "token"]),
        )
    };
    let auth = &req.cms.operations.auth;
    let mut result = auth.reset_password(req.clone(), args).await?;
    let cookie = login_cookie(&req, &collection, &result)?;
    hide_tokens(&collection, &mut result);
    let message = req.t("authentication:passwordResetSuccessfully");
    answer(&with_message(message, &result)?, Some(cookie))
}

async fn unlock(req: Req) -> Result<Response> {
    let req = read_data(&req).await?;
    let collection = collection_of(&req)?;
    let data = names(&collection, &data_of(&req));
    let args = Unlock::new(collection.slug.as_str(), data);
    req.cms.operations.auth.unlock(req.clone(), args).await?;
    answer(&json!({ "message": req.t("general:success") }), None)
}

async fn verify_email(req: Req) -> Result<Response> {
    let collection = collection_of(&req)?;
    let token = req.route_params.text("id").unwrap_or_default();
    let args = VerifyEmail::new(collection.slug.as_str(), token);
    let auth = &req.cms.operations.auth;
    auth.verify_email(req.clone(), args).await?;
    let message = req.t("authentication:accountVerified");
    answer(&json!({ "message": message }), None)
}

async fn reveal_api_key(req: Req) -> Result<Response> {
    let collection = collection_of(&req)?;
    let refuse = |status, error: &str| json_response(status, &json!({ "error": error }));
    let forbidden = || refuse(StatusCode::FORBIDDEN, "Forbidden");
    let id = req.route_params.text("id").unwrap_or_default();
    let has_text_ids = collection.custom_id_type.map_or_else(
        || req.cms.db.default_id_type() == IdType::Text,
        |id_type| id_type == IdType::Text,
    );
    let id = match id.parse() {
        Ok(number) if !has_text_ids => Id::Number(number),
        _ => Id::Text(id.into()),
    };
    match find_api_key(&req, &collection, id).await {
        Ok(Some(api_key)) => {
            let mut response = json_response(StatusCode::OK, &json!({ "apiKey": api_key }))?;
            let headers = response.headers_mut();
            headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
            Ok(response)
        }
        Ok(None) => refuse(StatusCode::NOT_FOUND, "Not found"),
        Err(error) if error.is("Forbidden") || error.is("UnauthorizedError") => forbidden(),
        Err(error) => Err(error),
    }
}
