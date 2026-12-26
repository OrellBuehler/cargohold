use cargohold_contracts::{
    Document, DocumentExt, Req, Result, SanitizedCollection, Value, Where,
    db::{Create, FindOne},
    field,
};
use cargohold_fields::js::is_truthy;

use crate::{
    encoding::random_hex,
    login::LoginOptions,
    password::new_password,
    session::{has_id, sessions, without_expired},
    user::{Collection, auth_of, context, invalid},
};

fn is_given(data: &Document, name: &str) -> bool {
    data.text(name).is_some_and(|value| !value.is_empty())
}

pub fn ensure_username_or_email(
    req: &Req,
    collection: &SanitizedCollection,
    data: &Document,
    original: Option<&Document>,
) -> Result<()> {
    let Some(auth) = collection.auth.get() else {
        return Ok(());
    };
    let is_optional = auth
        .login_with_username
        .get()
        .is_some_and(|options| !options.require_email && !options.require_username);
    if auth.disable_local_strategy.is_enabled() || !is_optional {
        return Ok(());
    }
    let is_missing = match original {
        None => !is_given(data, "email") && !is_given(data, "username"),
        Some(original) => [("email", "username"), ("username", "email")]
            .into_iter()
            .any(|(cleared, other)| {
                data.contains_key(cleared)
                    && !is_given(data, cleared)
                    && !is_given(data, other)
                    && (data.contains_key(other) || !is_given(original, other))
            }),
    };
    if is_missing {
        let message = "Username or email is required";
        let errors = ["username", "email"].map(|path| (path, message.into()));
        return Err(invalid(req, collection, errors));
    }
    Ok(())
}

pub async fn register(req: &Req, collection: &Collection, mut data: Document) -> Result<Document> {
    let auth = auth_of(collection)?;
    let custom_id = collection.custom_id_type.and_then(|_| data.id());
    if !auth.disable_local_strategy.is_enabled() {
        for name in ["email", "username"] {
            if let Some(Value::String(text)) = data.get_mut(name) {
                *text = text.to_lowercase().trim().into();
            }
        }
        if auth.verify.is_enabled() {
            let is_verified = is_truthy(data.get("_verified"));
            data.insert("_verified".into(), is_verified.into());
            data.insert("_verificationToken".into(), random_hex::<20>()?.into());
        }
        reject_known(req, collection, &data).await?;
        let password = data.shift_remove("password").unwrap_or_default();
        let password = password.as_str().unwrap_or_default();
        let password = new_password(req, collection, password).await?;
        data.insert("hash".into(), password.hash.into());
        data.insert("salt".into(), password.salt.into());
    }
    let create = Create {
        custom_id,
        ..Create::new(collection.slug.as_str(), data)
    };
    req.cms.db.create(&context(req), create).await
}

async fn reject_known(req: &Req, collection: &Collection, data: &Document) -> Result<()> {
    let options = LoginOptions::of(auth_of(collection)?);
    let known = |name: &str| field(name).equals(data.get(name).cloned().unwrap_or_default());
    let filter = if options.username {
        let mut filters = Vec::new();
        if options.email && is_given(data, "email") {
            filters.push(known("email"));
        }
        if is_given(data, "username") {
            filters.push(known("username"));
        }
        Where::any_of(filters)
    } else {
        known("email")
    };
    let find = FindOne::new(collection.slug.as_str()).filter(filter);
    if req.cms.db.find_one(&context(req), find).await?.is_none() {
        return Ok(());
    }
    let error = match options.username {
        true => ("username", req.t("error:usernameAlreadyRegistered")),
        false => ("email", req.t("error:userEmailAlreadyRegistered")),
    };
    Err(invalid(req, collection, [error]))
}

pub async fn change_password(
    req: &Req,
    collection: &Collection,
    stored: &Document,
    data: &mut Document,
    password: &str,
) -> Result<()> {
    let password = new_password(req, collection, password).await?;
    data.shift_remove("password");
    data.insert("hash".into(), password.hash.into());
    data.insert("salt".into(), password.salt.into());
    if !auth_of(collection)?.use_sessions {
        return Ok(());
    }
    let current = req
        .user
        .as_ref()
        .filter(|user| user.collection() == collection.slug && user.id() == stored.id())
        .and_then(|user| user.text("_sid"));
    let mut kept = without_expired(sessions(stored));
    kept.retain(|session| current.is_some_and(|sid| has_id(session, sid)));
    data.insert("sessions".into(), kept.into());
    Ok(())
}
