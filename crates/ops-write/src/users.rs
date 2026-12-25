use cargohold_auth::hash_password;
use cargohold_contracts::{
    Document, DocumentExt, Entity, Error, FieldError, Req, Result, SanitizedCollection, Value,
    db::FindOne, document, field,
};

use crate::db_context;

const MIN_PASSWORD_LENGTH: usize = 3;

pub(crate) async fn with_password_hash(
    req: &Req,
    collection: &SanitizedCollection,
    mut data: Document,
) -> Result<Document> {
    let Some(auth) = collection.auth.get() else {
        return Ok(data);
    };
    for (is_used, what) in [
        (
            auth.login_with_username.is_enabled(),
            "login with a username",
        ),
        (auth.use_api_key.is_enabled(), "API keys"),
        (auth.verify.is_enabled(), "email verification"),
        (
            auth.disable_local_strategy.is_enabled(),
            "users without a password",
        ),
    ] {
        if is_used {
            return Err(Error::not_implemented(what));
        }
    }

    let email = data.text("email").unwrap_or_default();
    let email = email.to_lowercase().trim().to_string();
    if email.is_empty() {
        return Err(invalid(
            req,
            collection,
            "email",
            req.t("validation:required"),
        ));
    }
    data.insert("email".into(), email.as_str().into());
    let existing = FindOne::new(collection.slug.as_str()).filter(field("email").equals(email));
    if req
        .cms
        .db
        .find_one(&db_context(req), existing)
        .await?
        .is_some()
    {
        let message = req.t("error:userEmailAlreadyRegistered");
        return Err(invalid(req, collection, "email", message));
    }

    let password = match data.shift_remove("password") {
        Some(Value::String(password)) => password,
        _ => String::new(),
    };
    if let Some(message) = password_error(req, &password) {
        return Err(invalid(req, collection, "password", message));
    }
    let hashed = hash_password(&password, req.cms.config.auth.password_hash_iterations).await?;
    data.insert("hash".into(), hashed.hash.into());
    data.insert("salt".into(), hashed.salt.into());
    Ok(data)
}

fn password_error(req: &Req, password: &str) -> Option<String> {
    let length = password.encode_utf16().count();
    let max_length = req.cms.config.default_max_text_length;
    if password.is_empty() {
        Some(req.t("validation:required"))
    } else if length < MIN_PASSWORD_LENGTH {
        let vars = document! { "minLength": MIN_PASSWORD_LENGTH };
        Some(req.t_with("validation:longerThanMin", &vars))
    } else if length as i64 > max_length {
        let vars = document! { "maxLength": max_length };
        Some(req.t_with("validation:shorterThanMax", &vars))
    } else {
        None
    }
}

fn invalid(req: &Req, collection: &SanitizedCollection, path: &str, message: String) -> Error {
    let error = FieldError {
        label: None,
        locale: None,
        message,
        path: path.into(),
        table_name: None,
    };
    let entity = Entity::Collection(&collection.slug);
    Error::validation(&req.i18n, Some(entity), None, vec![error])
}
