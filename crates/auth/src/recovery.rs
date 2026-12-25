use std::sync::Arc;

use cargohold_contracts::{
    AccessArgs, AfterForgotPasswordArgs, BeforeValidateArgs, Document, DocumentExt, DocumentRef,
    EntityConfig, Error, FieldOperation, ForgotPassword, HookOperation, LoginResult, Operation,
    OperationArgs, Req, ResetPassword, Result, Unlock, UpdateById, ValidateArgs, ValidateEvent,
    Validity, Value, VerifyEmail, Where,
    db::{FindOne, UpdateOne},
    document, execute_access, field, now_iso,
};
use cargohold_hooks::{after_operation, before_operation, run_hooks};
use http::{StatusCode, header::USER_AGENT};

use crate::{
    encoding::{iso_in, random_hex},
    extract::header,
    login::{LoginOptions, ReadBack, enter, forget_failures, normalized},
    mail::{AuthEmail, admin_url, send},
    password::hash_password,
    session::{NewSession, create_auth_token, revoke_session, user_agent_label},
    user::{Collection, LOCAL_STRATEGY, auth_of, context, id_of, invalid, mark, without_trash},
};

const RESET_EXPIRATION: i64 = 3_600_000;

fn login_filter(req: &Req, collection: &Collection, data: &Document) -> Result<Where> {
    let auth = auth_of(collection)?;
    if auth.disable_local_strategy.is_enabled() {
        return Err(Error::forbidden(&req.i18n));
    }
    let options = LoginOptions::of(auth);
    let email = normalized(data, "email").filter(|_| options.email);
    let username = normalized(data, "username").filter(|_| options.username);
    let filter = match (email, username) {
        (Some(email), _) => field("email").equals(email),
        (None, Some(username)) => field("username").equals(username),
        (None, None) => {
            let name = if options.username {
                "username"
            } else {
                "email"
            };
            return Err(Error::api(
                format!("Missing {name}."),
                StatusCode::BAD_REQUEST,
            ));
        }
    };
    Ok(without_trash(collection, filter))
}

struct Reservation {
    id: Value,
    requested_at: String,
}

async fn reserve(
    req: &Req,
    collection: &Collection,
    filter: Where,
    interval: i64,
) -> Result<Option<(Document, Reservation)>> {
    let requested = || field("resetPasswordRequestedAt");
    let is_free = Where::any_of([
        requested().exists(false),
        requested().equals(Value::Null),
        requested().less_than_equal(iso_in(-interval)),
    ]);
    let requested_at = now_iso();
    let data = document! { "resetPasswordRequestedAt": requested_at.as_str() };
    let update = UpdateOne::new(collection.slug.as_str(), data)
        .options(document! { "atomic": true })
        .filter(filter.and(is_free));
    let outside = req.with(|parts| parts.transaction = None);
    let user = req.cms.db.update_one(&context(&outside), update).await?;
    Ok(user.map(|user| {
        let reservation = Reservation {
            id: user.get("id").cloned().unwrap_or_default(),
            requested_at,
        };
        (user, reservation)
    }))
}

impl Reservation {
    async fn release(self, req: &Req, collection: &Collection) {
        let data = document! { "resetPasswordRequestedAt": null };
        let filter = field("id")
            .equals(self.id)
            .and(field("resetPasswordRequestedAt").equals(self.requested_at));
        let update = UpdateOne::new(collection.slug.as_str(), data)
            .options(document! { "atomic": true })
            .returning(false)
            .filter(filter);
        let outside = req.with(|parts| parts.transaction = None);
        if let Err(error) = req.cms.db.update_one(&context(&outside), update).await {
            tracing::error!("Allowing another password reset failed with {error}");
        }
    }
}

pub(crate) async fn forgot_password(req: Req, args: ForgotPassword) -> Result<Option<String>> {
    let collection = req.cms.collection(&args.collection)?.clone();
    let filter = login_filter(&req, &collection, &args.data)?;
    let mut request = ForgottenPassword {
        collection: collection.clone(),
        filter,
        reservation: None,
        has_sent: false,
    };
    let result = {
        let request = &mut request;
        req.transaction(|req| async move { request.start(req, args).await })
            .await
    };
    if result.is_err()
        && !request.has_sent
        && let Some(reservation) = request.reservation
    {
        reservation.release(&req, &collection).await;
    }
    result
}

struct ForgottenPassword {
    collection: Collection,
    filter: Where,
    reservation: Option<Reservation>,
    has_sent: bool,
}

impl ForgottenPassword {
    async fn start(&mut self, req: Req, args: ForgotPassword) -> Result<Option<String>> {
        let collection = &self.collection;
        let options = &auth_of(collection)?.forgot_password;
        let operation = HookOperation::ForgotPassword;
        let override_access = args.override_access;
        let args = before_operation(&req, collection, operation, override_access, args).await?;

        let filter = self.filter.clone();
        let interval = options.min_request_interval;
        let user = if !args.disable_email && interval > 0 {
            let reserved = reserve(&req, collection, filter, interval).await?;
            reserved.map(|(user, reservation)| {
                self.reservation = Some(reservation);
                user
            })
        } else {
            let find = FindOne::new(collection.slug.as_str()).filter(filter);
            req.cms.db.find_one(&context(&req), find).await?
        };
        let Some(user) = user else {
            return Ok(None);
        };

        let token = random_hex::<20>()?;
        let expiration = options.expiration.or(args.expiration);
        let data = document! {
            "resetPasswordExpiration": iso_in(expiration.unwrap_or(RESET_EXPIRATION)),
            "resetPasswordToken": token.as_str(),
        };
        let slug = collection.slug.as_str();
        let update = UpdateById::new(slug, id_of(&user)?, data).override_access(true);
        let write = &req.cms.operations.write;
        let user = write.update_by_id(req.clone(), update).await?;

        if !args.disable_email {
            let url = admin_url(
                &req,
                &format!("{}/{token}", req.cms.config.admin.routes.reset),
            );
            let email = AuthEmail {
                html: options.generate_email_html.as_ref(),
                subject: options.generate_email_subject.as_ref(),
                default_html: format!(
                    "{}\n    <a href=\"{url}\">{url}</a>\n    {}",
                    req.t("authentication:youAreReceivingResetPassword"),
                    req.t("authentication:youDidNotRequestPassword"),
                ),
                default_subject: req.t("authentication:resetYourPassword"),
            };
            send(&req, &user, &token, email).await?;
            self.has_sent = true;
        }

        let args = OperationArgs::from(args);
        for hook in &collection.hooks.after_forgot_password {
            let args = AfterForgotPasswordArgs {
                args: args.clone(),
                collection: collection.clone(),
                req: req.clone(),
            };
            hook.call(args).await?;
        }
        let token = Some(token);
        after_operation(&req, collection, operation, override_access, &args, token).await
    }
}

pub(crate) async fn reset_password(req: Req, args: ResetPassword) -> Result<LoginResult> {
    let collection = req.cms.collection(&args.collection)?.clone();
    if !args.data.contains_key("token") || !args.data.contains_key("password") {
        return Err(Error::api(
            "Missing required data.",
            StatusCode::BAD_REQUEST,
        ));
    }
    if auth_of(&collection)?.disable_local_strategy.is_enabled() {
        return Err(Error::forbidden(&req.i18n));
    }
    req.transaction(|req| async move {
        let mut started = None;
        let result = reset(&req, &collection, args, &mut started).await;
        if let (Err(_), Some((mut user, sid))) = (&result, started) {
            let _ = revoke_session(&req, &collection, &mut user, &sid).await;
        }
        result
    })
    .await
}

async fn reset(
    req: &Req,
    collection: &Collection,
    args: ResetPassword,
    started: &mut Option<(Document, String)>,
) -> Result<LoginResult> {
    let auth = auth_of(collection)?;
    let slug = collection.slug.as_str();
    let operation = HookOperation::ResetPassword;
    let override_access = args.override_access;
    let args = before_operation(req, collection, operation, override_access, args).await?;

    let find_user = async || {
        let token = args.data.text("token").filter(|token| !token.is_empty())?;
        let filter = field("resetPasswordExpiration")
            .greater_than(now_iso())
            .and(field("resetPasswordToken").equals(token));
        let find = FindOne::new(slug).filter(without_trash(collection, filter));
        req.cms.db.find_one(&context(req), find).await.transpose()
    };
    let user = find_user().await.unwrap_or_else(|| {
        Err(Error::api(
            "Token is either invalid or has expired.",
            StatusCode::FORBIDDEN,
        ))
    })?;
    let password = args.data.text("password").unwrap_or_default();
    check_password(req, collection, &user, password, override_access).await?;
    let iterations = req.cms.config.auth.password_hash_iterations;
    let password = hash_password(password, iterations).await?;

    let mut data = user.clone();
    data.insert("salt".into(), password.salt.into());
    data.insert("hash".into(), password.hash.into());
    data.insert("resetPasswordExpiration".into(), now_iso().into());
    if auth.max_login_attempts > 0 {
        data.insert("lockUntil".into(), Value::Null);
        data.insert("loginAttempts".into(), 0.into());
    }
    if auth.verify.is_enabled() {
        let is_verified = user.get("_verified") == Some(&Value::Bool(true));
        data.insert("_verified".into(), is_verified.into());
    }
    let mut data = run_hooks(&collection.hooks.before_validate, data, |data| {
        BeforeValidateArgs {
            data,
            original_doc: None,
            operation: Operation::Update,
            collection: collection.clone(),
            draft: false,
            req: req.clone(),
        }
    })
    .await?;
    if auth.use_sessions {
        data.insert("sessions".into(), Vec::<Value>::new().into());
    }
    data.retain(|name, value| user.get(name) != Some(value));
    data.insert("updatedAt".into(), Value::Null);
    let update = UpdateOne::new(slug, data).id(id_of(&user)?);
    let updated = req.cms.db.update_one(&context(req), update).await?;
    let mut user = updated.ok_or_else(|| Error::not_found(&req.i18n))?;
    mark(&mut user, collection, LOCAL_STRATEGY);

    let session = NewSession {
        kind: "login".into(),
        label: header(&req.headers, USER_AGENT.as_str()).and_then(user_agent_label),
        metadata: None,
    };
    let email = user.text("email").map(str::to_owned);
    let email = email.as_deref();
    let token = create_auth_token(req, collection, &mut user, email, session, false).await?;
    *started = token.sid.map(|sid| (user.clone(), sid));

    let read = ReadBack {
        depth: args.depth,
        override_access,
        show_hidden_fields: false,
    };
    let (req, user) = enter(req, collection, &mut user, &token.token, &read).await?;
    let result = LoginResult {
        token: Some(token.token),
        user: Some(user),
        ..LoginResult::default()
    };
    let args = OperationArgs::from(args);
    after_operation(&req, collection, operation, override_access, &args, result).await
}

async fn check_password(
    req: &Req,
    collection: &Collection,
    user: &Document,
    password: &str,
    override_access: bool,
) -> Result<()> {
    let own = collection
        .flattened_fields
        .iter()
        .find(|field| field.name() == Some("password"));
    let Some((own, validate)) = own.and_then(|own| Some((own, own.validate.as_ref()?))) else {
        return Ok(());
    };
    let mut data = user.clone();
    data.insert("password".into(), password.into());
    let args = ValidateArgs {
        value: Some(password.into()),
        req: req.clone(),
        field: own.field.clone(),
        entity: Some(EntityConfig::Collection(collection.clone())),
        id: user.id(),
        operation: Some(FieldOperation::Update),
        event: Some(ValidateEvent::Submit),
        override_access,
        path: vec!["password".into()],
        previous_value: None,
        preferences: None,
        data: Arc::new(data.clone()),
        sibling_data: DocumentRef::from(data),
        block_data: None,
    };
    match validate.call(args).await? {
        Validity::Valid => Ok(()),
        Validity::Invalid(message) => Err(invalid(req, collection, [("password", message)])),
    }
}

pub(crate) async fn unlock(req: Req, args: Unlock) -> Result<bool> {
    let collection = req.cms.collection(&args.collection)?.clone();
    let mut filter = login_filter(&req, &collection, &args.data)?;
    let operation = HookOperation::Unlock;
    let args = before_operation(&req, &collection, operation, args.override_access, args).await?;
    req.transaction(|req| async move {
        if !args.override_access {
            let access_args = AccessArgs::new(&req, &collection.slug);
            let access = collection.access.unlock.as_ref();
            if let Some(access) = execute_access(access, access_args, false).await?.filter() {
                filter = access.and(filter);
            }
        }
        let find = FindOne::new(collection.slug.as_str()).filter(filter);
        let user = req.cms.db.find_one(&context(&req), find).await?;
        let user = user.ok_or_else(|| Error::forbidden(&req.i18n))?;
        forget_failures(&req, &collection, &user).await?;
        Ok(true)
    })
    .await
}

pub(crate) async fn verify_email(req: Req, args: VerifyEmail) -> Result<bool> {
    let collection = req.cms.collection(&args.collection)?.clone();
    if auth_of(&collection)?.disable_local_strategy.is_enabled() {
        return Err(Error::forbidden(&req.i18n));
    }
    let slug = collection.slug.as_str();
    let filter = field("_verificationToken").equals(args.token);
    let data = document! {
        "_verificationToken": null,
        "_verified": true,
        "updatedAt": null,
    };
    let update = UpdateOne::new(slug, data).filter(without_trash(&collection, filter));
    let updated = req.cms.db.update_one(&context(&req), update).await?;
    if updated.is_none() {
        return Err(Error::api(
            "Verification token is invalid.",
            StatusCode::FORBIDDEN,
        ));
    }
    Ok(true)
}
