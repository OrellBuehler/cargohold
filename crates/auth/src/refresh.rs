use cargohold_contracts::{
    AfterRefreshArgs, Api, Document, Error, HookOperation, Id, OperationArgs, Refresh,
    RefreshHookArgs, RefreshResult, Req, Result, User, Value, db::FindOne, now_iso,
};
use cargohold_hooks::{after_operation, before_operation, reject_write_in_validation};
use http::StatusCode;
use serde::Deserialize;

use crate::{
    encoding::iso_in,
    keyring::Keyring,
    session::{
        extend_session, has_id, refresh_count, refresh_expiration, refresh_token, revoke_session,
        sessions, sign_token, without_expired,
    },
    user::{
        Collection, LOCAL_STRATEGY, auth_of, by_id, context, id_of, mark, with_read_access,
        without_trash,
    },
};

const REUSE_INTERVAL: i64 = 30_000;

pub struct Redeemed {
    pub collection: Collection,
    pub exp: i64,
    pub refresh_token: String,
    pub token: String,
    pub user: Document,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Contents {
    collection: String,
    refresh_count: i64,
    sid: String,
    #[serde(rename = "userID")]
    user_id: Id,
}

pub(crate) async fn refresh(req: Req, args: Refresh) -> Result<RefreshResult> {
    let collection = req.cms.collection(&args.collection)?.clone();
    let i18n = req.i18n.clone();
    let result = req
        .transaction(|req| async move { refresh_in(&req, &collection, args).await })
        .await?;
    result.ok_or_else(|| Error::forbidden(&i18n))
}

async fn refresh_in(
    req: &Req,
    collection: &Collection,
    args: Refresh,
) -> Result<Option<RefreshResult>> {
    let operation = HookOperation::Refresh;
    let args = before_operation(req, collection, operation, false, args).await?;
    let (req, result) = match &args.refresh_token {
        Some(token) if !token.is_empty() => {
            match with_refresh_token(req, collection, &args, token).await? {
                Some(refreshed) => refreshed,
                None => return Ok(None),
            }
        }
        _ => (req.clone(), with_token(req, collection, &args).await?),
    };
    let depth = match req.api {
        Api::GraphQL => 0,
        Api::Rest | Api::Local | Api::Mcp => auth_of(collection)?.depth,
    };
    let user = result.user.to_document();
    let user = with_read_access(&req, collection, user, Some(depth), false, false).await?;
    let result = RefreshResult { user, ..result };
    for hook in &collection.hooks.after_refresh {
        let args = AfterRefreshArgs {
            exp: result.exp,
            token: result.refreshed_token.clone(),
            collection: collection.clone(),
            req: req.clone(),
        };
        hook.call(args).await?;
    }
    let args = OperationArgs::from(args);
    after_operation(&req, collection, operation, false, &args, result)
        .await
        .map(Some)
}

async fn find_user(req: &Req, collection: &Collection, id: &Id) -> Result<Document> {
    let find = FindOne {
        locale: req.locale.as_ref().map(|locale| locale.as_str().into()),
        ..FindOne::new(collection.slug.as_str()).filter(without_trash(collection, by_id(id)))
    };
    let user = req.cms.db.find_one(&context(req), find).await?;
    user.ok_or_else(|| Error::not_found(&req.i18n))
}

async fn run_refresh_hooks(
    req: &Req,
    collection: &Collection,
    args: &Refresh,
    user: &Document,
) -> Result<Option<RefreshResult>> {
    for hook in &collection.hooks.refresh {
        let args = RefreshHookArgs {
            args: args.clone(),
            user: user.clone(),
            req: req.clone(),
        };
        if let Some(result) = hook.call(args).await? {
            return Ok(Some(result));
        }
    }
    Ok(None)
}

async fn with_token(req: &Req, collection: &Collection, args: &Refresh) -> Result<RefreshResult> {
    let forbidden = || Error::forbidden(&req.i18n);
    let current = req.user.as_ref().ok_or_else(forbidden)?;
    if current.collection() != collection.slug {
        return Err(Error::api("Incorrect collection", StatusCode::FORBIDDEN));
    }
    let auth = auth_of(collection)?;
    let id = id_of(current)?;
    let find = FindOne::new(collection.slug.as_str()).filter(by_id(&id));
    let stored = req.cms.db.find_one(&context(req), find).await?;
    let mut stored = stored.ok_or_else(forbidden)?;

    let sid = current.get("_sid").and_then(Value::as_str);
    if auth.use_sessions && !auth.disable_local_strategy.is_enabled() {
        let sid = sid.ok_or_else(forbidden)?;
        let expiration = auth.token_expiration;
        extend_session(req, collection, &mut stored, sid, expiration, |_| {})
            .await?
            .ok_or_else(forbidden)?;
    }

    let mut user = find_user(req, collection, &id).await?;
    user.insert("collection".into(), current.collection().into());
    let strategy = current.get("_strategy").cloned();
    user.extend(strategy.map(|strategy| ("_strategy".into(), strategy)));
    if let Some(result) = run_refresh_hooks(req, collection, args, &user).await? {
        return Ok(result);
    }
    let email = user.get("email").and_then(Value::as_str);
    let token = sign_token(req, collection, current, email, sid)?;
    Ok(RefreshResult {
        exp: token.exp,
        refreshed_token: token.text,
        refresh_token: None,
        set_cookie: true,
        user: user.into(),
    })
}

async fn with_refresh_token(
    req: &Req,
    collection: &Collection,
    args: &Refresh,
    refresh_token: &str,
) -> Result<Option<(Req, RefreshResult)>> {
    let slug = Some(collection.slug.as_str());
    let Some(redeemed) = redeem_refresh_token(req, slug, refresh_token, None).await? else {
        return Ok(None);
    };
    let mut user = find_user(req, collection, &id_of(&redeemed.user)?).await?;
    mark(&mut user, collection, LOCAL_STRATEGY);
    let req = req.with(|parts| parts.user = Some(User::from(user.clone())));
    let replaced = run_refresh_hooks(&req, collection, args, &user).await?;
    let result = RefreshResult {
        refresh_token: Some(redeemed.refresh_token),
        ..replaced.unwrap_or_else(|| RefreshResult {
            exp: redeemed.exp,
            refreshed_token: redeemed.token,
            refresh_token: None,
            set_cookie: true,
            user: user.into(),
        })
    };
    Ok(Some((req, result)))
}

pub async fn redeem_refresh_token(
    req: &Req,
    only_collection: Option<&str>,
    token: &str,
    reuse_interval: Option<i64>,
) -> Result<Option<Redeemed>> {
    reject_write_in_validation(req)?;
    let config = &req.cms.config;
    let Some(contents) = read(&config.secret, token) else {
        return Ok(None);
    };
    if only_collection.is_some_and(|slug| slug != contents.collection) {
        return Ok(None);
    }
    let Some(collection) = config.collection(&contents.collection) else {
        return Ok(None);
    };
    let find = FindOne::new(collection.slug.as_str())
        .filter(without_trash(collection, by_id(&contents.user_id)));
    let Some(mut user) = req.cms.db.find_one(&context(req), find).await? else {
        return Ok(None);
    };
    let session = without_expired(sessions(&user))
        .into_iter()
        .find(|session| has_id(session, &contents.sid));
    let is_verified = !auth_of(collection)?.verify.is_enabled()
        || user.get("_verified") == Some(&Value::Bool(true));
    let Some(mut session) = session.filter(|_| is_verified) else {
        return Ok(None);
    };

    let count = refresh_count(&session);
    let refreshed_at = session.get("refreshedAt").and_then(Value::as_str);
    let is_recent =
        refreshed_at.is_some_and(|time| *time > *iso_in(-reuse_interval.unwrap_or(REUSE_INTERVAL)));
    if contents.refresh_count == count {
        let expiration = refresh_expiration(collection)?;
        let sid = &contents.sid;
        let extended = extend_session(req, collection, &mut user, sid, expiration, |session| {
            session.insert("refreshCount".into(), (count + 1).into());
            session.insert("refreshedAt".into(), now_iso().into());
        });
        session = extended.await?.unwrap_or(session);
    } else if contents.refresh_count != count - 1 || !is_recent {
        revoke_session(req, collection, &mut user, &contents.sid).await?;
        return Ok(None);
    }

    let email = user.get("email").and_then(Value::as_str);
    let token = sign_token(req, collection, &user, email, Some(&contents.sid))?;
    Ok(Some(Redeemed {
        collection: collection.clone(),
        exp: token.exp,
        refresh_token: refresh_token(req, collection, &id_of(&user)?, &session)?,
        token: token.text,
        user,
    }))
}

fn read(secret: &str, token: &str) -> Option<Contents> {
    let token = Some(token).filter(|token| token.starts_with("v1:"))?;
    let contents = Keyring::new([secret]).ok()?.decrypt(token).ok()?;
    serde_json::from_str(&contents).ok()
}
