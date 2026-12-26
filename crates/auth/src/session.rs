use cargohold_contracts::{
    Document, DocumentExt, Id, Req, Result, Value, db::UpdateOne, document, json, now_iso,
};
use cargohold_hooks::reject_write_in_validation;

use crate::{
    encoding::{iso_in, uuid},
    keyring::Keyring,
    token::{self, Token},
    user::{Collection, LOCAL_STRATEGY, auth_of, context, id_of, mark},
};

const REFRESH_EXPIRATION: i64 = 30 * 24 * 60 * 60;

#[derive(Clone, Debug, Default)]
pub struct NewSession {
    pub kind: Option<String>,
    pub label: Option<String>,
    pub metadata: Option<Value>,
}

pub struct AuthToken {
    pub token: String,
    pub exp: i64,
    pub sid: Option<String>,
    pub refresh_token: Option<String>,
}

pub(crate) fn sessions(user: &Document) -> Vec<Value> {
    let sessions = user.get("sessions").and_then(Value::as_array);
    sessions.cloned().unwrap_or_default()
}

pub(crate) fn has_id(session: &Value, id: &str) -> bool {
    session.get("id").and_then(Value::as_str) == Some(id)
}

pub(crate) fn without_expired(mut sessions: Vec<Value>) -> Vec<Value> {
    let now = now_iso();
    sessions.retain(|session| {
        let expires = session.get("expiresAt").and_then(Value::as_str);
        expires.is_some_and(|expires| *expires > *now)
    });
    sessions
}

pub(crate) async fn save_sessions(
    req: &Req,
    collection: &Collection,
    user: &mut Document,
    sessions: Vec<Value>,
) -> Result<()> {
    user.insert("sessions".into(), sessions.clone().into());
    let data = document! { "sessions": sessions, "updatedAt": null };
    let update = UpdateOne::new(collection.slug.as_str(), data)
        .id(id_of(user)?)
        .returning(false);
    req.cms.db.update_one(&context(req), update).await?;
    Ok(())
}

async fn add_session(
    req: &Req,
    collection: &Collection,
    user: &mut Document,
    new: NewSession,
    expiration: i64,
) -> Result<Option<Value>> {
    if !auth_of(collection)?.use_sessions {
        return Ok(None);
    }
    let mut session = document! {
        "id": uuid()?,
        "type": new.kind,
        "createdAt": now_iso(),
        "expiresAt": iso_in(expiration * 1000),
    };
    session.extend(new.label.map(|label| ("label".into(), label.into())));
    session.extend(new.metadata.map(|metadata| ("metadata".into(), metadata)));
    let session = Value::Object(session);
    let mut all = without_expired(sessions(user));
    all.push(session.clone());
    save_sessions(req, collection, user, all).await?;
    mark(user, collection, LOCAL_STRATEGY);
    Ok(Some(session))
}

pub(crate) async fn extend_session(
    req: &Req,
    collection: &Collection,
    user: &mut Document,
    sid: &str,
    expiration: i64,
    change: impl FnOnce(&mut Document),
) -> Result<Option<Value>> {
    let mut all = sessions(user);
    let session = all
        .iter_mut()
        .find(|session| has_id(session, sid))
        .and_then(Value::as_object_mut);
    let Some(session) = session else {
        return Ok(None);
    };
    change(session);
    let expires = iso_in(expiration * 1000);
    if session.text("expiresAt").is_none_or(|old| *old < *expires) {
        session.insert("expiresAt".into(), expires.into());
    }
    let session = Value::Object(session.clone());
    save_sessions(req, collection, user, without_expired(all)).await?;
    Ok(Some(session))
}

pub async fn revoke_session(
    req: &Req,
    collection: &Collection,
    user: &mut Document,
    sid: &str,
) -> Result<()> {
    reject_write_in_validation(req)?;
    let mut all = sessions(user);
    if all.is_empty() || !auth_of(collection)?.use_sessions {
        return Ok(());
    }
    all.retain(|session| !has_id(session, sid));
    save_sessions(req, collection, user, all).await
}

pub(crate) fn refresh_expiration(collection: &Collection) -> Result<i64> {
    let options = auth_of(collection)?.refresh_tokens.get();
    Ok(options.map_or(REFRESH_EXPIRATION, |options| options.expiration))
}

pub async fn create_auth_token(
    req: &Req,
    collection: &Collection,
    user: &mut Document,
    email: Option<Value>,
    session: NewSession,
    with_refresh_token: bool,
) -> Result<AuthToken> {
    reject_write_in_validation(req)?;
    let expiration = if with_refresh_token {
        refresh_expiration(collection)?
    } else {
        auth_of(collection)?.token_expiration
    };
    let session = add_session(req, collection, user, session, expiration).await?;
    let sid = session.as_ref().and_then(|session| session.get("id"));
    let sid = sid.and_then(Value::as_str);
    let Token { text, exp } = sign_token(req, collection, user, email, sid)?;
    let refresh_token = match &session {
        Some(session) if with_refresh_token => {
            Some(refresh_token(req, collection, &id_of(user)?, session)?)
        }
        _ => None,
    };
    Ok(AuthToken {
        token: text,
        exp,
        sid: sid.map(Into::into),
        refresh_token,
    })
}

pub(crate) fn sign_token(
    req: &Req,
    collection: &Collection,
    user: &Document,
    email: Option<Value>,
    sid: Option<&str>,
) -> Result<Token> {
    token::sign(
        &Keyring::of(&req.cms.config)?,
        token::claims(collection, user, email, sid),
        auth_of(collection)?.token_expiration,
    )
}

pub(crate) fn refresh_token(
    req: &Req,
    collection: &Collection,
    user: &Id,
    session: &Value,
) -> Result<String> {
    let contents = json!({
        "collection": collection.slug,
        "refreshCount": refresh_count(session),
        "sid": session.get("id"),
        "userID": user,
    });
    Keyring::of(&req.cms.config)?.encrypt(&contents.to_string())
}

pub(crate) fn refresh_count(session: &Value) -> i64 {
    let count = session.get("refreshCount").and_then(Value::as_i64);
    count.unwrap_or(0)
}

pub(crate) fn user_agent_label(user_agent: &str) -> Option<String> {
    let find = |names: &[(&'static str, &[&str])]| {
        let mut names = names.iter();
        let found = names.find(|(_, marks)| marks.iter().any(|mark| user_agent.contains(mark)));
        found.map(|(name, _)| *name)
    };
    let browser = find(&[
        ("Edge", &["Edg/", "Edge/", "EdgA/", "EdgiOS/"]),
        ("Opera", &["OPR/", "Opera"]),
        ("Samsung Internet", &["SamsungBrowser/"]),
        ("Firefox", &["Firefox/", "FxiOS/"]),
        ("Chrome", &["Chrome/", "CriOS/"]),
        ("Safari", &["Safari/"]),
    ]);
    let system = find(&[
        ("iOS", &["iPhone", "iPad", "iPod"]),
        ("Android", &["Android"]),
        ("ChromeOS", &["CrOS"]),
        ("macOS", &["Macintosh", "Mac OS X"]),
        ("Windows", &["Windows"]),
        ("Linux", &["Linux"]),
    ]);
    match (browser, system) {
        (Some(browser), Some(system)) => Some(format!("{browser} on {system}")),
        (one, other) => one.or(other).map(Into::into),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_name_browser_and_system() {
        let chrome = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
        for (user_agent, label) in [
            (chrome, Some("Chrome on macOS")),
            (
                "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
                Some("Firefox on Linux"),
            ),
            ("curl/8.0 (Windows)", Some("Windows")),
            ("node", None),
        ] {
            assert_eq!(user_agent_label(user_agent).as_deref(), label);
        }
        let edge = format!("{chrome} Edg/140.0.0.0");
        assert_eq!(user_agent_label(&edge).as_deref(), Some("Edge on macOS"));
    }
}
