use cargohold_contracts::{
    AfterLogoutArgs, AfterMeArgs, Api, Create, Error, FindById, HasFirstUser, Id, Login,
    LoginResult, Logout, Me, MeHookArgs, MeResult, RegisterFirstUser, Req, Result, UpdateById,
    User, Value, Where, db::FindOne, document,
};
use cargohold_hooks::run_hooks;
use http::StatusCode;

use crate::{
    login::login,
    register::ensure_username_or_email,
    session::{has_id, save_sessions, sessions},
    token,
    user::{Collection, auth_of, by_id, context, id_of, without_trash},
};

pub(crate) async fn me(req: Req, args: Me) -> Result<MeResult> {
    let collection = req.cms.collection(&args.collection)?.clone();
    let mut result = MeResult::default();
    if let Some(user) = req.user.clone() {
        if user.collection() != collection.slug {
            return Ok(result);
        }
        result = current_user(&req, &collection, &user, args).await?;
    }
    run_hooks(&collection.hooks.after_me, result, |response| AfterMeArgs {
        response,
        collection: collection.clone(),
        req: req.clone(),
    })
    .await
}

async fn current_user(
    req: &Req,
    collection: &Collection,
    user: &User,
    args: Me,
) -> Result<MeResult> {
    let auth = auth_of(collection)?;
    let depth = match req.api {
        Api::GraphQL => 0,
        Api::Rest | Api::Local | Api::Mcp => args.depth.unwrap_or(auth.depth),
    };
    let find = FindById {
        depth: Some(depth),
        draft: args.draft,
        joins: args.joins.clone(),
        populate: args.populate.clone(),
        select: args.select.clone(),
        ..FindById::new(collection.slug.as_str(), id_of(user)?)
    };
    let found = req.cms.operations.read.find_by_id(req.clone(), find);
    let Some(mut found) = found.await? else {
        return Err(Error::not_found(&req.i18n));
    };
    found.insert("collection".into(), collection.slug.as_str().into());
    found.extend(
        user.get("_strategy")
            .map(|strategy| ("_strategy".into(), strategy.clone())),
    );

    let mut result = MeResult::default();
    for hook in &collection.hooks.me {
        let hook_args = MeHookArgs {
            args: args.clone(),
            user: found.clone(),
            req: req.clone(),
        };
        if let Some(replaced) = hook.call(hook_args).await? {
            result.user = replaced.user;
            result.exp = replaced.exp;
            break;
        }
    }
    result.collection = Some(collection.slug.clone());
    if result.user.is_none() {
        result.user = Some(found.into());
        if let Some(token) = args.current_token.filter(|token| !token.is_empty()) {
            result.exp = token::expiration(&token);
            result.token = (!auth.remove_token_from_responses).then_some(token);
        }
    }
    Ok(result)
}

pub(crate) async fn logout(req: Req, args: Logout) -> Result<bool> {
    let collection = req.cms.collection(&args.collection)?.clone();
    let no_user = || Error::api("No User", StatusCode::BAD_REQUEST);
    let user = req.user.clone().ok_or_else(no_user)?;
    if user.collection() != collection.slug {
        return Err(Error::api("Incorrect collection", StatusCode::FORBIDDEN));
    }
    req.transaction(|req| async move {
        for hook in &collection.hooks.after_logout {
            let args = AfterLogoutArgs {
                collection: collection.clone(),
                req: req.clone(),
            };
            hook.call(args).await?;
        }
        let auth = auth_of(&collection)?;
        if auth.disable_local_strategy.is_enabled() || !auth.use_sessions {
            return Ok(true);
        }
        let find = FindOne::new(collection.slug.as_str())
            .filter(without_trash(&collection, by_id(&id_of(&user)?)));
        let stored = req.cms.db.find_one(&context(&req), find).await?;
        let mut stored = stored.ok_or_else(no_user)?;
        let mut remaining = sessions(&stored);
        let current = user.get("_sid").and_then(Value::as_str);
        remaining.retain(|session| {
            !args.all_sessions && !current.is_some_and(|sid| has_id(session, sid))
        });
        save_sessions(&req, &collection, &mut stored, remaining).await?;
        Ok(true)
    })
    .await
}

pub(crate) async fn has_first_user(req: Req, args: HasFirstUser) -> Result<bool> {
    let collection = req.cms.collection(&args.collection)?;
    has_users(&req, collection).await
}

async fn has_users(req: &Req, collection: &Collection) -> Result<bool> {
    let find =
        FindOne::new(collection.slug.as_str()).filter(without_trash(collection, Where::default()));
    Ok(req.cms.db.find_one(&context(req), find).await?.is_some())
}

pub(crate) async fn register_first_user(req: Req, args: RegisterFirstUser) -> Result<LoginResult> {
    let collection = req.cms.collection(&args.collection)?.clone();
    if auth_of(&collection)?.disable_local_strategy.is_enabled() {
        return Err(Error::forbidden(&req.i18n));
    }
    req.transaction(|req| async move {
        ensure_username_or_email(&req, &collection, &args.data, None)?;
        if has_users(&req, &collection).await? {
            return Err(Error::forbidden(&req.i18n));
        }
        let slug = collection.slug.as_str();
        let write = &req.cms.operations.write;
        let create = Create::new(slug, args.data.clone()).override_access(true);
        let user = write.create(req.clone(), create).await?;
        if auth_of(&collection)?.verify.is_enabled() {
            let id: Id = id_of(&user)?;
            let update = UpdateById::new(slug, id, document! { "_verified": true });
            let update = update.override_access(true);
            write.update_by_id(req.clone(), update).await?;
        }
        login(req.clone(), Login::new(slug, args.data)).await
    })
    .await
}
