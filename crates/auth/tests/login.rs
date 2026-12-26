mod common;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use cargohold::{
    Auth, Create, DocumentExt, Error, ForgotPassword, LocalApi, Login, LoginHookArgs,
    LoginWithUsername, Operation, RefreshTokens, Result, UpdateById, Value, VerifyOptions,
    document, json,
};
use cargohold_auth::hash_password;
use http::StatusCode;

use crate::common::{PASSWORD, add_user, change_user, run, stored_user, users, watch};

#[test]
fn the_first_user_registers_and_is_logged_in() {
    run(users(Auth::default()), async |client| {
        let init = client.send("GET", "/api/users/init", json!({})).await;
        assert_eq!(init.body, json!({ "initialized": false }));

        let data = json!({ "email": "dev@example.com", "password": PASSWORD, "name": "Dev" });
        let answer = client.post("/api/users/first-register", data.clone()).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert_eq!(answer.body["user"]["name"], "Dev");
        for secret in ["password", "hash", "salt"] {
            assert_eq!(answer.body["user"].get(secret), None, "{secret}");
        }
        let token = answer.body["token"].as_str().unwrap();
        assert!(
            answer
                .cookie
                .starts_with(&format!("payload-token={token};"))
        );

        let init = client.send("GET", "/api/users/init", json!({})).await;
        assert_eq!(init.body, json!({ "initialized": true }));
        let answer = client.post("/api/users/first-register", data).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN);
    });
}

#[test]
fn a_hidden_token_of_the_first_user_is_only_in_the_cookie() {
    let auth = Auth {
        refresh_tokens: RefreshTokens::default().into(),
        remove_token_from_responses: true,
        ..Auth::default()
    };
    run(users(auth), async |client| {
        let data = json!({ "email": "dev@example.com", "password": PASSWORD });
        let answer = client.post("/api/users/first-register", data).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert_eq!(answer.body["user"]["email"], "dev@example.com");
        assert!(answer.body.get("exp").is_some());
        assert_eq!(answer.body.get("token"), None);
        assert_eq!(answer.body.get("refreshToken"), None);
        let (cookie, _) = answer.cookie.split_once(';').unwrap();
        let token = cookie.strip_prefix("payload-token=").unwrap();
        assert!(client.with_token(&token.into()).sees_users().await);
    });
}

#[test]
fn tokens_work_until_logout() {
    run(users(Auth::default()), async |client| {
        add_user(&client).await;
        assert!(!client.sees_users().await);
        assert_eq!(client.login("wrong").await.status, StatusCode::UNAUTHORIZED);

        let first = client.login(PASSWORD).await;
        assert_eq!(first.status, StatusCode::OK, "{}", first.body);
        let second = client.login(PASSWORD).await;
        let first = client.with_token(&first.body["token"]);
        let second = client.with_token(&second.body["token"]);
        assert!(first.sees_users().await && second.sees_users().await);

        let refreshed = first.post("/api/users/refresh-token", json!({})).await;
        assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
        let refreshed = client.with_token(&refreshed.body["refreshedToken"]);
        assert!(refreshed.sees_users().await);

        let answer = first.post("/api/users/logout", json!({})).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert!(answer.cookie.starts_with("payload-token=;"));
        assert!(!first.sees_users().await && !refreshed.sees_users().await);
        assert!(second.sees_users().await);

        let path = "/api/users/logout?allSessions=true";
        assert_eq!(second.post(path, json!({})).await.status, StatusCode::OK);
        assert!(!second.sees_users().await);
        let answer = client.post("/api/users/logout", json!({})).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    });
}

#[test]
fn cookies_log_in_too() {
    run(users(Auth::default()), async |client| {
        add_user(&client).await;
        let answer = client.login(PASSWORD).await;
        let cookie = answer.cookie.split(';').next().unwrap();
        assert!(client.with("cookie", cookie.into()).sees_users().await);
    });
}

#[test]
fn repeated_failures_lock_the_user() {
    let auth = Auth {
        max_login_attempts: 2,
        ..Auth::default()
    };
    run(users(auth), async |client| {
        add_user(&client).await;
        for _ in 0..2 {
            assert_eq!(client.login("wrong").await.status, StatusCode::UNAUTHORIZED);
        }
        assert_eq!(
            client.login(PASSWORD).await.status,
            StatusCode::UNAUTHORIZED
        );
        let user = stored_user(&client).await;
        assert!(user.text("lockUntil").is_some());
    });
}

#[test]
fn a_success_clears_the_failures() {
    let auth = Auth {
        max_login_attempts: 2,
        ..Auth::default()
    };
    run(users(auth), async |client| {
        add_user(&client).await;
        for _ in 0..3 {
            assert_eq!(client.login("wrong").await.status, StatusCode::UNAUTHORIZED);
            assert_eq!(client.login(PASSWORD).await.status, StatusCode::OK);
        }
    });
}

#[test]
fn a_failing_hook_ends_the_new_session() {
    let collection = users(Auth::default()).before_login(async |_: LoginHookArgs| -> Result<()> {
        Err(Error::internal("Not today."))
    });
    run(collection, async |client| {
        add_user(&client).await;
        let data = document! { "email": "dev@example.com", "password": PASSWORD };
        client
            .cms
            .login(Login::new("users", data))
            .await
            .unwrap_err();
        let user = stored_user(&client).await;
        let sessions = user.get("sessions").and_then(Value::as_array);
        assert!(sessions.is_none_or(Vec::is_empty), "{sessions:?}");
    });
}

#[test]
fn a_validation_cannot_log_in() {
    run(users(Auth::default()), async |client| {
        add_user(&client).await;
        let req = client.cms.request(Default::default());
        let req = req.with(|parts| parts.operation = Some(Operation::Validate));
        let data = document! { "email": "dev@example.com", "password": "wrong" };
        let login = Login::new("users", data.clone()).req(&req);
        let forgot = ForgotPassword::new("users", data).req(&req);
        let errors = [
            client.cms.login(login).await.unwrap_err(),
            client.cms.forgot_password(forgot).await.unwrap_err(),
        ];
        for error in errors {
            assert_eq!(
                error.message,
                "Payload writes are not allowed during validation."
            );
        }
        let user = stored_user(&client).await;
        assert_eq!(user["loginAttempts"], 0);
        assert_eq!(user.get("resetPasswordRequestedAt"), None);
    });
}

#[test]
fn an_email_registers_once() {
    run(users(Auth::default()), async |client| {
        add_user(&client).await;
        let data = document! { "email": " DEV@example.com", "password": PASSWORD };
        let create = Create::new("users", data).override_access(true);
        let error = client.cms.create(create).await.unwrap_err();
        assert_eq!(error.status, StatusCode::BAD_REQUEST);
    });
}

#[test]
fn a_password_changed_during_login_stays() {
    run(users(Auth::default()), async |client| {
        add_user(&client).await;
        let changed = hash_password("changed", 100_000).await.unwrap();
        let change = document! { "hash": changed.hash.as_str(), "salt": changed.salt.as_str() };
        let outdated = hash_password(PASSWORD, 600_000).await.unwrap();
        change_user(
            &client,
            document! { "hash": outdated.hash, "salt": outdated.salt },
        )
        .await;

        let (cms, watched) = watch(&client.cms);
        *watched.new_password.lock().unwrap() = Some(change);
        let data = document! { "email": "dev@example.com", "password": PASSWORD };
        cms.login(Login::new("users", data)).await.unwrap();
        let stored = stored_user(&client).await;
        assert_eq!(stored["hash"], changed.hash.as_str());
        assert_eq!(stored["salt"], changed.salt.as_str());
    });
}

fn claims(token: &Value) -> Value {
    let payload = token.as_str().unwrap().split('.').nth(1).unwrap();
    serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).unwrap()).unwrap()
}

#[test]
fn a_token_names_the_email_of_the_login() {
    let auth = Auth {
        login_with_username: LoginWithUsername::default().into(),
        ..Auth::default()
    };
    run(users(auth), async |client| {
        let data = document! { "username": "dev", "password": PASSWORD };
        let create = Create::new("users", data.clone()).override_access(true);
        client.cms.create(create).await.unwrap();

        let local = client.cms.login(Login::new("users", data)).await.unwrap();
        assert_eq!(claims(&local.token.into())["email"], json!(null));
        let data = json!({ "username": "dev", "password": PASSWORD });
        let login = client.post("/api/users/login", data).await;
        assert_eq!(claims(&login.body["token"])["email"], "");
    });
}

#[test]
fn fields_for_login_take_every_value() {
    let auth = Auth {
        verify: VerifyOptions::default().into(),
        ..Auth::default()
    };
    run(users(auth), async |client| {
        let data = document! {
            "email": "dev@example.com",
            "password": PASSWORD,
            "_verified": "0",
            "sessions": [{ "id": "a" }],
        };
        let create = Create::new("users", data).override_access(true);
        client.cms.create(create).await.unwrap();
        let user = stored_user(&client).await;
        assert_eq!(user["_verified"], true);
        assert_eq!(user["sessions"][0]["id"], "a");

        let data = document! { "_verified": 1 };
        let update = UpdateById::new("users", user.id().unwrap(), data);
        client
            .cms
            .update_by_id(update.override_access(true))
            .await
            .unwrap();
        assert_eq!(stored_user(&client).await["_verified"], 1);
    });
}
