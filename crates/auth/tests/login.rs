mod common;

use std::sync::{Arc, Mutex};

use cargohold::{
    Auth, Cms, CmsParts, Create, Document, DocumentExt, Error, IdType, LocalApi, Login,
    LoginHookArgs, Page, Result, Value,
    db::{Database, DbContext, Find, FindOne, UpdateOne},
    document, json,
};
use cargohold_auth::hash_password;
use http::StatusCode;

use crate::common::{PASSWORD, add_user, change_user, run, stored_user, users};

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
fn an_email_registers_once() {
    run(users(Auth::default()), async |client| {
        add_user(&client).await;
        let data = document! { "email": " DEV@example.com", "password": PASSWORD };
        let create = Create::new("users", data).override_access(true);
        let error = client.cms.create(create).await.unwrap_err();
        assert_eq!(error.status, StatusCode::BAD_REQUEST);
    });
}

struct ChangesPassword {
    inner: Arc<dyn Database>,
    change: Mutex<Option<Document>>,
}

#[async_trait::async_trait]
impl Database for ChangesPassword {
    fn name(&self) -> &str {
        self.inner.name()
    }

    fn default_id_type(&self) -> IdType {
        self.inner.default_id_type()
    }

    async fn find(&self, context: &DbContext, args: Find) -> Result<Page> {
        self.inner.find(context, args).await
    }

    async fn find_one(&self, context: &DbContext, args: FindOne) -> Result<Option<Document>> {
        self.inner.find_one(context, args).await
    }

    async fn update_one(&self, context: &DbContext, args: UpdateOne) -> Result<Option<Document>> {
        let change = match args.data.contains_key("hash") {
            true => self.change.lock().unwrap().take(),
            false => None,
        };
        if let Some(data) = change {
            let id = self.inner.find_one(context, FindOne::new("users")).await?;
            let update = UpdateOne::new("users", data).id(id.unwrap().id().unwrap());
            self.inner.update_one(context, update).await?;
        }
        self.inner.update_one(context, args).await
    }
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

        let cms = Cms::new(CmsParts {
            db: Arc::new(ChangesPassword {
                inner: client.cms.db.clone(),
                change: Mutex::new(Some(change)),
            }),
            config: client.cms.config.clone(),
            email: None,
            kv: client.cms.kv.clone(),
            operations: client.cms.operations.clone(),
        });
        let data = document! { "email": "dev@example.com", "password": PASSWORD };
        cms.login(Login::new("users", data)).await.unwrap();
        let stored = stored_user(&client).await;
        assert_eq!(stored["hash"], changed.hash.as_str());
        assert_eq!(stored["salt"], changed.salt.as_str());
    });
}
