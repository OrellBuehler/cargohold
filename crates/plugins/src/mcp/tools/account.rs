use std::sync::Arc;

use cargohold_contracts::{
    Authenticate, Document, DocumentExt, Error, FindById, ForgotPassword, Login, RequestOptions,
    ResetPassword, Result, Unlock, Value, VerifyEmail, document, json,
};
use cargohold_js::Js;
use cargohold_local_api::LocalApi;
use http::{HeaderMap, HeaderName, HeaderValue};

use super::{Call, ToolResponse, document, json_block};

pub(super) async fn run(name: &str, call: &Call) -> Result<ToolResponse> {
    let result = match name {
        "auth" => status(call).await,
        "forgotPassword" => forgot_password(call).await,
        "login" => login(call).await,
        "resetPassword" => reset_password(call).await,
        "unlock" => unlock(call).await,
        _ => verify(call).await,
    };
    Ok(result.unwrap_or_else(|error| {
        let slug = &call.data.slug;
        tracing::error!(
            "[plugin-mcp] Error in {name} tool on {slug}: {}",
            error.message
        );
        ToolResponse::text(format!(
            "❌ **Error in {name}** on {slug}: {}",
            error.message
        ))
    }))
}

fn picked(call: &Call, names: &[&str]) -> Document {
    let values = names.iter().map(|name| (*name, call.input(name).clone()));
    values
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

fn custom_headers(call: &Call) -> Result<HeaderMap> {
    let mut headers = HeaderMap::new();
    for (name, value) in call.input("headers").as_object().into_iter().flatten() {
        let invalid = |error: String| Error::internal(error);
        let name = HeaderName::try_from(name).map_err(|error| invalid(error.to_string()))?;
        let value = HeaderValue::try_from(value.to_text());
        headers.append(name, value.map_err(|error| invalid(error.to_string()))?);
    }
    Ok(headers)
}

async fn status(call: &Call) -> Result<ToolResponse> {
    let cms = &call.data.req.cms;
    let headers = Arc::new(custom_headers(call)?);
    let req = cms.request(RequestOptions::default());
    let req = req.with(|parts| parts.headers = headers.clone());
    let args = Authenticate {
        headers,
        ..Authenticate::default()
    };
    let result = cms.auth(Some(&req), args).await?;
    let mut status = document! { "permissions": result.permissions };
    if !result.response_headers.is_empty() {
        status.insert("responseHeaders".into(), json!({}));
    }
    let user = match result.user {
        Some(user) => {
            let req = req.with(|parts| parts.user = Some(user.clone()));
            let known = user.to_document();
            let id = user.id().ok_or_else(|| Error::unauthorized(&req.i18n))?;
            let find = FindById::new(user.collection(), id)
                .override_access(call.mcp.override_access)
                .req(&req);
            let mut own = cms.find_by_id(find).await?.unwrap_or_default();
            for name in ["_sid", "_strategy", "collection"] {
                if let Some(value) = known.get(name) {
                    own.insert(name.into(), value.clone());
                }
            }
            own.into()
        }
        None => Value::Null,
    };
    status.insert("user".into(), user);
    let text = format!(
        "# Authentication Status\n\n{}",
        json_block(&status.clone().into())
    );
    Ok(ToolResponse::text(text).doc(status))
}

async fn forgot_password(call: &Call) -> Result<ToolResponse> {
    let (req, slug) = (&call.data.req, call.data.slug.as_str());
    let args = ForgotPassword::new(slug, picked(call, &["email"])).override_access(false);
    req.cms.forgot_password(args.req(req)).await?;
    Ok(ToolResponse::text(
        "If an account matches that email, password reset instructions have been sent.",
    ))
}

async fn login(call: &Call) -> Result<ToolResponse> {
    let (cms, slug) = (&call.data.req.cms, call.data.slug.as_str());
    let args = Login::new(slug, picked(call, &["email", "password"]))
        .depth(call.input("depth").as_i64().unwrap_or_default())
        .override_access(call.mcp.override_access);
    let result = document(cms.login(args).await?)?;
    let text = format!(
        "# Login Successful\n\n**User:** {}\n**Collection:** {slug}\n\n{}",
        call.input("email").to_text(),
        json_block(&result.clone().into())
    );
    Ok(ToolResponse::text(text).doc(result))
}

async fn reset_password(call: &Call) -> Result<ToolResponse> {
    let (cms, slug) = (&call.data.req.cms, call.data.slug.as_str());
    let args = ResetPassword::new(slug, picked(call, &["password", "token"]))
        .override_access(call.mcp.override_access);
    let result = document(cms.reset_password(args).await?)?;
    let text = format!(
        "# Password Reset Successful\n\n**Collection:** {slug}\n\n{}",
        json_block(&result.clone().into())
    );
    Ok(ToolResponse::text(text).doc(result))
}

fn outcome(is_done: bool) -> &'static str {
    if is_done { "Success" } else { "Failed" }
}

async fn unlock(call: &Call) -> Result<ToolResponse> {
    let (req, slug) = (&call.data.req, call.data.slug.as_str());
    let args = Unlock::new(slug, picked(call, &["email"]))
        .override_access(call.mcp.override_access)
        .req(req);
    let result = req.cms.unlock(args).await?;
    let text = format!(
        "# Account Unlocked\n\n**Collection:** {slug}\n**Email:** {}\n**Result:** {}",
        call.input("email").to_text(),
        outcome(result)
    );
    Ok(ToolResponse::text(text).doc(document! { "result": result }))
}

async fn verify(call: &Call) -> Result<ToolResponse> {
    let (cms, slug) = (&call.data.req.cms, call.data.slug.as_str());
    let args = VerifyEmail::new(slug, call.input("token").to_text());
    let result = cms.verify_email(args).await?;
    let text = format!(
        "# Email Verification Successful\n\n**Collection:** {slug}\n**Result:** {}",
        outcome(result)
    );
    Ok(ToolResponse::text(text).doc(document! { "result": result }))
}
