use cargohold_contracts::{
    Auth, Document, DocumentExt, Error, HookOperation, Login, LoginHookArgs, LoginResult,
    OperationArgs, Req, Result, SanitizedCollection, Toggle, User, Value, Where,
    db::{FindOne, UpdateOne},
    document, field, json, now_iso,
};
use cargohold_hooks::{after_operation, before_operation, run_hooks};
use http::header::USER_AGENT;

use crate::{
    encoding::iso_in,
    extract::header,
    password::{PasswordHash, hash_password},
    session::{
        NewSession, create_auth_token, revoke_session, save_sessions, sessions, user_agent_label,
    },
    user::{
        Collection, LOCAL_STRATEGY, auth_of, by_id, context, id_of, invalid, mark,
        with_read_access, without_trash,
    },
};

pub(crate) struct LoginOptions {
    pub email: bool,
    pub username: bool,
}

impl LoginOptions {
    pub(crate) fn of(auth: &Auth) -> Self {
        let username = auth.login_with_username.get();
        Self {
            email: username.is_none_or(|options| options.allow_email_login),
            username: username.is_some(),
        }
    }
}

pub(crate) fn normalized(data: &Document, name: &str) -> Option<String> {
    let text = data.text(name)?.to_lowercase().trim().to_string();
    Some(text).filter(|text| !text.is_empty())
}

fn is_locked(user: &Document) -> bool {
    user.text("lockUntil")
        .is_some_and(|until| *until > *now_iso())
}

fn attempts(user: &Document) -> i64 {
    let attempts = user.get("loginAttempts").and_then(Value::as_i64);
    attempts.unwrap_or(0)
}

struct Credentials {
    email: Option<String>,
    username: Option<String>,
    password: String,
    with_username: bool,
}

fn credentials(
    req: &Req,
    collection: &SanitizedCollection,
    auth: &Auth,
    data: &Document,
) -> Result<Credentials> {
    let options = LoginOptions::of(auth);
    let email = normalized(data, "email");
    let username = normalized(data, "username");
    let required = |path| (path, req.t("validation:required"));
    match (options.email, options.username) {
        (false, _) if username.is_none() => {
            return Err(invalid(req, collection, [required("username")]));
        }
        (_, false) if email.is_none() => {
            return Err(invalid(req, collection, [required("email")]));
        }
        _ if email.is_none() && username.is_none() => {
            let errors = [required("email"), required("username")];
            return Err(invalid(req, collection, errors));
        }
        _ => {}
    }
    let password = data.text("password").unwrap_or_default();
    if password.trim().is_empty() {
        return Err(invalid(req, collection, [required("password")]));
    }
    Ok(Credentials {
        with_username: options.username && username.is_some(),
        email,
        username,
        password: password.into(),
    })
}

fn filter(auth: &Auth, credentials: &Credentials) -> Where {
    let options = LoginOptions::of(auth);
    let email = |value: &Option<String>| field("email").equals(value.clone());
    let username = |value: &Option<String>| field("username").equals(value.clone());
    let given = &credentials.username;
    match (options.email, options.username) {
        (true, true) if given.is_some() => username(given).or(email(given)),
        (true, true) => email(&credentials.email).or(username(&credentials.email)),
        (false, true) => username(given),
        (_, false) => email(&credentials.email),
    }
}

fn check_lock(req: &Req, user: &Document) -> Result<()> {
    if is_locked(user) {
        return Err(Error::locked_auth(&req.i18n));
    }
    Ok(())
}

pub(crate) async fn login(req: Req, args: Login) -> Result<LoginResult> {
    let collection = req.cms.collection(&args.collection)?.clone();
    let auth = auth_of(&collection)?;
    if auth.disable_local_strategy.is_enabled() {
        return Err(Error::forbidden(&req.i18n));
    }
    let override_access = args.override_access;
    let operation = HookOperation::Login;
    let args = before_operation(&req, &collection, operation, override_access, args).await?;

    let credentials = credentials(&req, &collection, auth, &args.data)?;
    let find = FindOne::new(collection.slug.as_str())
        .filter(without_trash(&collection, filter(auth, &credentials)));
    let user = req.cms.db.find_one(&context(&req), find).await?;
    let Some(mut user) = user else {
        let with_username = credentials.with_username;
        return Err(Error::authentication(&req.i18n, with_username));
    };
    check_lock(&req, &user)?;
    mark(&mut user, &collection, LOCAL_STRATEGY);

    let stored = match (user.text("hash"), user.text("salt")) {
        (Some(hash), Some(salt)) => Some(PasswordHash {
            hash: hash.into(),
            salt: salt.into(),
        }),
        _ => None,
    };
    let is_correct = match &stored {
        Some(stored) => stored.verify(&credentials.password).await?,
        None => false,
    };
    let Some(stored) = stored.filter(|_| is_correct) else {
        if auth.max_login_attempts > 0 {
            count_failure(&req, &collection, auth, &mut user).await?;
            check_lock(&req, &user)?;
        }
        return Err(Error::authentication(&req.i18n, false));
    };
    if auth.verify.is_enabled() && user.get("_verified") == Some(&Value::Bool(false)) {
        return Err(Error::unverified_email(&req.i18n));
    }

    req.transaction(|req| async move {
        let mut sid = None;
        let accepted = Accepted {
            args,
            credentials,
            stored,
        };
        let result = accept(&req, &collection, &mut user, accepted, &mut sid).await;
        if let (Err(_), Some(sid)) = (&result, sid) {
            let _ = revoke_session(&req, &collection, &mut user, &sid).await;
        }
        result
    })
    .await
}

struct Accepted {
    args: Login,
    credentials: Credentials,
    stored: PasswordHash,
}

async fn accept(
    req: &Req,
    collection: &Collection,
    user: &mut Document,
    accepted: Accepted,
    sid: &mut Option<String>,
) -> Result<LoginResult> {
    let auth = auth_of(collection)?;
    let db = &req.cms.db;
    let context = context(req);
    let Accepted {
        args,
        credentials,
        stored,
    } = accepted;

    if auth.max_login_attempts > 0 {
        let find = FindOne::new(collection.slug.as_str())
            .select(cargohold_contracts::Select::include([
                "lockUntil",
                "loginAttempts",
            ]))
            .filter(by_id(&id_of(user)?));
        let current = db.find_one(&context, find).await?.unwrap_or_default();
        for name in ["lockUntil", "loginAttempts"] {
            let value = current.get(name).cloned().unwrap_or_default();
            user.insert(name.into(), value);
        }
        check_lock(req, user)?;
    }

    let session = NewSession {
        kind: Some("login".into()),
        label: header(&req.headers, USER_AGENT.as_str()).and_then(user_agent_label),
        metadata: None,
    };
    let email = args.data.text("email");
    let email = email.map(|email| email.to_lowercase().trim().to_owned());
    let with_refresh_token = auth.refresh_tokens.is_enabled();
    let token = create_auth_token(
        req,
        collection,
        user,
        Some(email.into()),
        session,
        with_refresh_token,
    )
    .await?;
    sid.clone_from(&token.sid);

    let iterations = req.cms.config.auth.password_hash_iterations;
    if !stored.is_current(iterations) {
        let update = rehash(req, collection, user, &credentials.password, &stored);
        if let Err(error) = update.await {
            tracing::error!("Updating a stored password hash failed with {error}");
        }
    }
    forget_failures(req, collection, user).await?;

    let read = ReadBack {
        depth: args.depth,
        override_access: args.override_access,
        show_hidden_fields: args.show_hidden_fields,
    };
    let (req, user) = enter(req, collection, user, &token.token, &read).await?;
    let result = LoginResult {
        exp: Some(token.exp),
        refresh_token: token.refresh_token,
        token: Some(token.token),
        user: Some(user),
    };
    let override_access = args.override_access;
    let args = OperationArgs::from(args);
    let operation = HookOperation::Login;
    after_operation(&req, collection, operation, override_access, &args, result).await
}

pub(crate) struct ReadBack {
    pub depth: Option<i64>,
    pub override_access: bool,
    pub show_hidden_fields: bool,
}

pub(crate) async fn enter(
    req: &Req,
    collection: &Collection,
    user: &mut Document,
    token: &str,
    read: &ReadBack,
) -> Result<(Req, User)> {
    let hook_args = |req: &Req, token: Option<&str>, user: Document| LoginHookArgs {
        user,
        token: token.map(Into::into),
        collection: collection.clone(),
        req: req.clone(),
    };
    let before = &collection.hooks.before_login;
    *user = run_hooks(before, user.clone(), |user| hook_args(req, None, user)).await?;
    let req = req.with(|parts| parts.user = Some(User::from(user.clone())));
    let after = &collection.hooks.after_login;
    *user = run_hooks(after, user.clone(), |user| {
        hook_args(&req, Some(token), user)
    })
    .await?;
    let user = with_read_access(
        &req,
        collection,
        user.clone(),
        read.depth,
        read.override_access,
        read.show_hidden_fields,
    )
    .await?;
    Ok((req, user))
}

pub(crate) async fn forget_failures(
    req: &Req,
    collection: &Collection,
    user: &Document,
) -> Result<()> {
    if user.text("lockUntil").is_none() && attempts(user) == 0 {
        return Ok(());
    }
    let data = document! { "lockUntil": null, "loginAttempts": 0 };
    let update = UpdateOne::new(collection.slug.as_str(), data)
        .id(id_of(user)?)
        .returning(false);
    req.cms.db.update_one(&context(req), update).await?;
    Ok(())
}

async fn rehash(
    req: &Req,
    collection: &Collection,
    user: &Document,
    password: &str,
    stored: &PasswordHash,
) -> Result<()> {
    let new = hash_password(password, req.cms.config.auth.password_hash_iterations).await?;
    let filter = by_id(&id_of(user)?)
        .and(field("hash").equals(stored.hash.as_str()))
        .and(field("salt").equals(stored.salt.as_str()));
    let data = document! { "hash": new.hash, "salt": new.salt };
    let update = UpdateOne::new(collection.slug.as_str(), data)
        .filter(filter)
        .returning(false);
    req.cms.db.update_one(&context(req), update).await?;
    Ok(())
}

async fn count_failure(
    req: &Req,
    collection: &Collection,
    auth: &Auth,
    user: &mut Document,
) -> Result<()> {
    let outside = req.with(|parts| parts.transaction = None);
    let id = id_of(user)?;
    let lock_until = || Value::from(iso_in(auth.lock_time));
    let update = |data: Document| {
        let fields = cargohold_contracts::Select::include(["lockUntil", "loginAttempts"]);
        let update = UpdateOne::new(collection.slug.as_str(), data).id(id.clone());
        let context = context(&outside);
        async move { req.cms.db.update_one(&context, update.select(fields)).await }
    };
    let had_lock = user.text("lockUntil").is_some();
    let data = if had_lock {
        document! { "lockUntil": null, "loginAttempts": 1 }
    } else {
        let is_counted = user.get("loginAttempts").is_some_and(Value::is_number);
        let next = if is_counted {
            json!({ "$inc": 1 })
        } else {
            json!(1)
        };
        let mut data = document! { "loginAttempts": next };
        if attempts(user) + 1 >= auth.max_login_attempts {
            data.insert("lockUntil".into(), lock_until());
        }
        data
    };
    let updated = update(data).await?.unwrap_or_default();
    let Some(count) = updated.get("loginAttempts").and_then(Value::as_i64) else {
        return Err(Error::internal(
            "Failed to update login attempts or lockUntil for user",
        ));
    };
    let locked = updated.get("lockUntil").cloned().unwrap_or_default();
    let is_reached = count > auth.max_login_attempts;
    if had_lock || is_reached {
        user.insert("lockUntil".into(), locked);
    }
    user.insert("loginAttempts".into(), (count - 1).into());
    if count < auth.max_login_attempts || is_locked(&updated) {
        return Ok(());
    }

    let until = lock_until();
    update(document! { "lockUntil": until }).await?;
    if is_reached {
        user.insert("lockUntil".into(), until);
    }
    if !auth.use_sessions {
        return Ok(());
    }
    let find = FindOne::new(collection.slug.as_str())
        .select(cargohold_contracts::Select::include(["sessions"]))
        .filter(by_id(&id));
    let current = req.cms.db.find_one(&context(&outside), find).await?;
    let mut remaining = sessions(&current.unwrap_or_default());
    if remaining.is_empty() {
        return Ok(());
    }
    let recent = iso_in(-20_000);
    remaining.retain(|session| {
        let created = session.get("createdAt").and_then(Value::as_str);
        created.is_none_or(|created| *created <= *recent)
    });
    save_sessions(&outside, collection, user, remaining).await
}

pub(crate) fn hide_tokens(collection: &SanitizedCollection, result: &mut LoginResult) {
    if let Toggle::Enabled(auth) = &collection.auth
        && auth.remove_token_from_responses
    {
        result.token = None;
        result.refresh_token = None;
    }
}
