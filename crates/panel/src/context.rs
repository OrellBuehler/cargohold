use cargohold_contracts::{
    Document, Error, Locale, LocaleConfig, Permission, Permissions, Req, Result, User, Value,
};
use http::{StatusCode, header::COOKIE};
use tracing::error;

use crate::preferences;

pub(crate) struct Context {
    pub(crate) req: Req,
    pub(crate) user: Option<User>,
    pub(crate) permissions: Permissions,
}

impl Context {
    pub(crate) async fn new(req: Req, locale: Option<LocaleConfig>) -> Result<Self> {
        let locale = locale.map(|locale| Locale::Code(locale.code));
        let mut req = req.with(|parts| parts.locale = locale);
        let mut user = None;
        if let Some(raw) = req.user.clone() {
            match readable_user(&req, &raw).await {
                Ok(readable) => user = Some(readable),
                Err(error) => {
                    error!("the signed in user could not be read: {error}");
                    req = req.with(|parts| parts.user = None);
                }
            }
        }
        let auth = &req.cms.operations.auth;
        let permissions = auth.permissions(req.clone(), Permission::new()).await?;
        Ok(Self {
            req,
            user,
            permissions,
        })
    }
}

async fn readable_user(req: &Req, user: &User) -> Result<User> {
    let collection = req.cms.collection(user.collection())?;
    let depth = collection.auth.get().map(|auth| auth.depth);
    cargohold_auth::with_read_access(req, collection, user.to_document(), depth, false, false).await
}

fn known_locale(req: &Req, code: Option<&str>) -> Option<LocaleConfig> {
    let localization = req.cms.config.localization.as_ref()?;
    localization.locale(code?).cloned()
}

fn default_locale(req: &Req) -> Option<LocaleConfig> {
    let localization = req.cms.config.localization.as_ref()?;
    known_locale(req, Some(&localization.default_locale))
}

pub(crate) async fn chosen_locale(req: &Req, params: &Document) -> Result<Option<LocaleConfig>> {
    if req.cms.config.localization.is_none() {
        return Ok(None);
    }
    let from_params = params.get("locale").and_then(Value::as_str);
    let mut code = from_params
        .filter(|code| !code.is_empty())
        .map(str::to_owned);
    if req.user.is_none() {
        code = None;
    } else if let Some(code) = &code {
        preferences::set(req, preferences::LOCALE, code.as_str().into()).await?;
    } else {
        let preference = preferences::get(req, preferences::LOCALE).await?;
        code = preference.and_then(|value| Some(value.as_str()?.to_owned()));
    }
    Ok(known_locale(req, code.as_deref()).or_else(|| default_locale(req)))
}

pub(crate) async fn called_locale(req: &Req) -> Result<Option<LocaleConfig>> {
    if req.cms.config.localization.is_none() {
        return Ok(None);
    }
    match req.query.get("locale").and_then(Value::as_str) {
        Some(code) => match known_locale(req, Some(code)) {
            Some(locale) => Ok(Some(locale)),
            None => Err(Error::api("Invalid locale", StatusCode::BAD_REQUEST)),
        },
        None => chosen_locale(req, &Document::new()).await,
    }
}

pub(crate) fn cookie(req: &Req, name: &str) -> Option<String> {
    let name = format!("{}{name}", req.cms.config.cookie_prefix);
    let cookies = req.headers.get_all(COOKIE).into_iter();
    cookies
        .filter_map(|cookies| cookies.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .filter_map(|cookie| cookie.split_once('='))
        .filter(|(key, _)| key.trim() == name)
        .map(|(_, value)| value.trim().to_owned())
        .next_back()
}
