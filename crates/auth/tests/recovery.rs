mod common;

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst},
    },
    time::Duration,
};

use cargohold::{
    AccessArgs, Auth, AuthEmailArgs, Cms, Config, DocumentExt, EmailAdapter, EmailMessage, Error,
    ForgotPassword, ForgotPasswordOptions, LocalApi, LoginWithUsername, Memory, ResetPassword,
    Result, Value, VerifyOptions, document, json, text,
};
use http::StatusCode;

use crate::common::{Client, PASSWORD, add_user, change_user, run, run_config, stored_user, users};

const NEW_PASSWORD: &str = "another password";
const FUTURE: &str = "2999-01-01T00:00:00.000Z";

#[derive(Clone, Default)]
struct Outbox {
    sent: Arc<Mutex<Vec<EmailMessage>>>,
    failures: Arc<AtomicUsize>,
    delay: Arc<AtomicU64>,
}

#[async_trait::async_trait]
impl EmailAdapter for Outbox {
    fn name(&self) -> &str {
        "outbox"
    }

    fn default_from_address(&self) -> &str {
        "cms@example.com"
    }

    fn default_from_name(&self) -> &str {
        "CMS"
    }

    async fn send(&self, message: EmailMessage) -> Result<Value> {
        let count_down = |left: usize| left.checked_sub(1);
        if self.failures.try_update(SeqCst, SeqCst, count_down).is_ok() {
            return Err(Error::internal("Email provider unavailable"));
        }
        tokio::time::sleep(Duration::from_millis(self.delay.load(SeqCst))).await;
        self.sent.lock().unwrap().push(message);
        Ok(Value::Null)
    }
}

impl Outbox {
    fn take(&self) -> Vec<EmailMessage> {
        std::mem::take(&mut self.sent.lock().unwrap())
    }
}

fn run_with_email<F: Future<Output = ()>>(auth: Auth, test: impl FnOnce(Client, Outbox) -> F) {
    let outbox = Outbox::default();
    let mut config = Config::new("secret", Memory).collection(users(auth));
    config.settings.server_url = "https://example.com".into();
    config.settings.email = Some(outbox.clone().into());
    run_config(config, |client| test(client, outbox));
}

async fn reset(client: &Client, token: &str) -> common::Answer {
    let body = json!({ "password": NEW_PASSWORD, "token": token });
    client.post("/api/users/reset-password", body).await
}

#[test]
fn a_new_password_ends_all_sessions() {
    run(users(Auth::default()), async |client| {
        add_user(&client).await;
        let old = client.login(PASSWORD).await;
        let old = client.with_token(&old.body["token"]);
        assert_eq!(reset(&client, "").await.status, StatusCode::FORBIDDEN);
        change_user(
            &client,
            document! { "resetPasswordToken": "abc", "resetPasswordExpiration": FUTURE },
        )
        .await;
        assert_eq!(reset(&client, "abd").await.status, StatusCode::FORBIDDEN);

        let answer = reset(&client, "abc").await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert!(answer.cookie.starts_with("payload-token="));
        assert!(client.with_token(&answer.body["token"]).sees_users().await);
        assert!(!old.sees_users().await);

        assert_eq!(reset(&client, "abc").await.status, StatusCode::FORBIDDEN);
        assert_eq!(
            client.login(PASSWORD).await.status,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(client.login(NEW_PASSWORD).await.status, StatusCode::OK);
    });
}

#[test]
fn a_new_password_follows_the_rules_of_its_field() {
    let password = text("password").min_length(20);
    let users = users(Auth::default()).field(password);
    run(users, async |client| {
        let data = document! { "email": "dev@example.com", "password": PASSWORD.repeat(2) };
        let create = cargohold::Create::new("users", data).override_access(true);
        client.cms.create(create).await.unwrap();
        change_user(
            &client,
            document! { "resetPasswordToken": "abc", "resetPasswordExpiration": FUTURE },
        )
        .await;
        let answer = reset(&client, "abc").await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert_eq!(
            answer.body["errors"][0]["message"],
            "The following field is invalid: password"
        );
    });
}

#[test]
fn a_reset_refuses_empty_and_short_passwords() {
    run(users(Auth::default()), async |client| {
        add_user(&client).await;
        change_user(
            &client,
            document! { "resetPasswordToken": "abc", "resetPasswordExpiration": FUTURE },
        )
        .await;
        let before = stored_user(&client).await;
        let required = "This field is required.";
        let short = "This value must be longer than the minimum length of 3 characters.";
        for (data, message) in [
            (json!({ "token": "abc" }), required),
            (json!({ "token": "abc", "password": null }), required),
            (json!({ "token": "abc", "password": "" }), required),
            (json!({ "token": "abc", "password": "ab" }), short),
        ] {
            let answer = client.post("/api/users/reset-password", data).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{}", answer.body);
            let error = &answer.body["errors"][0]["data"]["errors"][0];
            assert_eq!(*error, json!({ "message": message, "path": "password" }));
            assert_eq!(answer.cookie, "");
        }
        assert_eq!(stored_user(&client).await, before);
        assert_eq!(client.login(PASSWORD).await.status, StatusCode::OK);
        assert_eq!(reset(&client, "abc").await.status, StatusCode::OK);
        assert_eq!(client.login(NEW_PASSWORD).await.status, StatusCode::OK);
    });
}

#[test]
fn a_missing_token_is_refused() {
    run(users(Auth::default()), async |client| {
        let args = ResetPassword::new("users", document! { "password": NEW_PASSWORD });
        let error = client.cms.reset_password(args).await.unwrap_err();
        assert_eq!(error.message, "Missing required data.");
    });
}

#[test]
fn admins_unlock_users() {
    let mut collection = users(Auth::default());
    collection.access =
        std::mem::take(&mut collection.access).unlock(|args: AccessArgs| args.user().is_some());
    run(collection, async |client| {
        add_user(&client).await;
        let admin = client.login(PASSWORD).await;
        let admin = client.with_token(&admin.body["token"]);
        change_user(
            &client,
            document! { "loginAttempts": 9, "lockUntil": FUTURE },
        )
        .await;
        assert_eq!(
            client.login(PASSWORD).await.status,
            StatusCode::UNAUTHORIZED
        );

        let body = json!({ "email": "dev@example.com" });
        let answer = client.post("/api/users/unlock", body.clone()).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN);
        let answer = admin.post("/api/users/unlock", json!({})).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        let answer = admin.post("/api/users/unlock", body).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert_eq!(client.login(PASSWORD).await.status, StatusCode::OK);
    });
}

#[test]
fn users_verify_their_email() {
    let auth = Auth {
        verify: VerifyOptions::default().into(),
        ..Auth::default()
    };
    run_with_email(auth, async |client, outbox| {
        add_user(&client).await;
        let user = stored_user(&client).await;
        let token = user.text("_verificationToken").unwrap();
        assert_eq!(user["_verified"], false);
        assert_eq!(client.login(PASSWORD).await.status, StatusCode::FORBIDDEN);

        let sent = outbox.take();
        let html = sent[0].html.as_deref().unwrap();
        assert!(html.contains(&format!("https://example.com/admin/users/verify/{token}")));
        assert_eq!(sent[0].from.as_deref(), Some("\"CMS\" <cms@example.com>"));
        assert_eq!(sent[0].subject.as_deref(), Some("Verify your email"));
        assert_eq!(sent[0].to, ["dev@example.com"]);

        let verify = async |token: &str| {
            let path = format!("/api/users/verify/{token}");
            client.post(&path, json!({})).await.status
        };
        assert_eq!(verify("nope").await, StatusCode::FORBIDDEN);
        assert_eq!(verify(token).await, StatusCode::OK);
        assert_eq!(verify(token).await, StatusCode::FORBIDDEN);
        assert_eq!(client.login(PASSWORD).await.status, StatusCode::OK);
    });
}

#[test]
fn forgotten_passwords_are_reset_by_email() {
    run_with_email(Auth::default(), async |client, outbox| {
        add_user(&client).await;
        let forgot = async |email: &str| {
            let body = json!({ "email": email });
            client.post("/api/users/forgot-password", body).await
        };
        let unknown = forgot("nobody@example.com").await;
        assert_eq!(unknown.status, StatusCode::OK);
        assert!(outbox.take().is_empty());

        let answer = forgot("DEV@example.com").await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert_eq!(answer.body, unknown.body);
        let user = stored_user(&client).await;
        let token = user.text("resetPasswordToken").unwrap();
        let sent = outbox.take();
        let html = sent[0].html.as_deref().unwrap();
        assert!(html.contains(&format!("https://example.com/admin/reset/{token}")));

        assert_eq!(forgot("dev@example.com").await.status, StatusCode::OK);
        assert!(outbox.take().is_empty(), "a second email within 15 seconds");
        assert_eq!(reset(&client, token).await.status, StatusCode::OK);
        assert_eq!(client.login(NEW_PASSWORD).await.status, StatusCode::OK);
    });
}

#[test]
fn apps_write_their_own_reset_email() {
    let forgot_password = ForgotPasswordOptions::default()
        .generate_email_html(|args: AuthEmailArgs| format!("use {}", args.token))
        .generate_email_subject(|args: AuthEmailArgs| {
            format!("Hi {}", args.user.text("email").unwrap())
        });
    let auth = Auth {
        forgot_password,
        login_with_username: LoginWithUsername::default().into(),
        ..Auth::default()
    };
    run_with_email(auth, async |client, outbox| {
        let data = document! {
            "email": "dev@example.com", "password": PASSWORD, "username": "Dev",
        };
        let create = cargohold::Create::new("users", data).override_access(true);
        client.cms.create(create).await.unwrap();
        let args = ForgotPassword::new("users", document! { "username": "dev" });
        let token = client.cms.forgot_password(args).await.unwrap().unwrap();
        let sent = outbox.take();
        assert_eq!(sent[0].html, Some(format!("use {token}")));
        assert_eq!(sent[0].subject.as_deref(), Some("Hi dev@example.com"));

        let args = ForgotPassword::new("users", document! { "email": "dev@example.com" });
        let error = client.cms.forgot_password(args).await.unwrap_err();
        assert_eq!(error.message, "Missing username.");
    });
}

async fn forgot(cms: Cms) -> Result<Option<String>> {
    let data = document! { "email": "dev@example.com" };
    cms.forgot_password(ForgotPassword::new("users", data))
        .await
}

#[test]
fn simultaneous_requests_send_one_email() {
    run_with_email(Auth::default(), async |client, outbox| {
        add_user(&client).await;
        outbox.delay.store(100, SeqCst);
        let first = tokio::spawn(forgot(client.cms.clone()));
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert!(forgot(client.cms.clone()).await.unwrap().is_none());
        assert!(first.await.unwrap().unwrap().is_some());
        assert_eq!(outbox.take().len(), 1);
    });
}

#[test]
fn a_failed_email_can_be_repeated_at_once() {
    run_with_email(Auth::default(), async |client, outbox| {
        add_user(&client).await;
        outbox.failures.store(1, SeqCst);
        let error = forgot(client.cms.clone()).await.unwrap_err();
        assert_eq!(error.message, "Email provider unavailable");
        assert!(forgot(client.cms.clone()).await.unwrap().is_some());
        assert_eq!(outbox.take().len(), 1);
    });
}

#[test]
fn expired_reset_tokens_are_refused() {
    run_with_email(Auth::default(), async |client, _| {
        add_user(&client).await;
        let token = forgot(client.cms.clone()).await.unwrap().unwrap();
        let data = document! { "resetPasswordExpiration": "2020-01-01T00:00:00.000Z" };
        change_user(&client, data).await;
        let answer = reset(&client, &token).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN);
        let message = &answer.body["errors"][0]["message"];
        assert_eq!(message, "Token is either invalid or has expired.");
        assert_eq!(client.login(PASSWORD).await.status, StatusCode::OK);
    });
}
