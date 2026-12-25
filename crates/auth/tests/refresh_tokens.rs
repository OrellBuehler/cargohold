mod common;

use std::time::Duration;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use cargohold::{
    Auth, DocumentExt, FieldAccessArgs, RefreshHookArgs, RefreshResult, RefreshTokens, Value,
    document, json, text,
};
use http::StatusCode;

use crate::common::{Answer, Client, PASSWORD, add_user, change_user, run, stored_user, users};

fn with_refresh_tokens(token_expiration: i64) -> Auth {
    Auth {
        refresh_tokens: RefreshTokens::default().into(),
        token_expiration,
        ..Auth::default()
    }
}

async fn refresh(client: &Client, token: &Value) -> Answer {
    let body = json!({ "refreshToken": token });
    client.post("/api/users/refresh-token", body).await
}

async fn change_session(client: &Client, name: &str, value: &str) {
    let mut sessions = stored_user(client).await["sessions"].clone();
    sessions[0][name] = value.into();
    let mut data = cargohold::Document::new();
    data.insert("sessions".into(), sessions);
    change_user(client, data).await;
}

#[test]
fn a_refresh_token_outlives_the_token() {
    run(users(with_refresh_tokens(1)), async |client| {
        add_user(&client).await;
        let login = client.login(PASSWORD).await.body;
        assert!(client.with_token(&login["token"]).sees_users().await);
        tokio::time::sleep(Duration::from_millis(2100)).await;
        assert!(!client.with_token(&login["token"]).sees_users().await);

        let refreshed = refresh(&client, &login["refreshToken"]).await;
        assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
        assert_ne!(refreshed.body["refreshToken"], login["refreshToken"]);
        let client = client.with_token(&refreshed.body["refreshedToken"]);
        assert!(client.sees_users().await);
    });
}

#[test]
fn a_used_refresh_token_ends_the_session() {
    run(users(with_refresh_tokens(7200)), async |client| {
        add_user(&client).await;
        let used = client.login(PASSWORD).await.body["refreshToken"].clone();
        let refreshed = refresh(&client, &used).await.body;
        assert_eq!(refresh(&client, &used).await.status, StatusCode::OK);
        let current = client.with_token(&refreshed["refreshedToken"]);
        assert!(current.sees_users().await);

        change_session(&client, "refreshedAt", "2020-01-01T00:00:00.000Z").await;
        assert_eq!(refresh(&client, &used).await.status, StatusCode::FORBIDDEN);
        let refreshed = refresh(&client, &refreshed["refreshToken"]).await;
        assert_eq!(refreshed.status, StatusCode::FORBIDDEN);
        assert!(!current.sees_users().await);
        let sessions = stored_user(&client).await.get("sessions").cloned();
        let sessions = sessions.as_ref().and_then(Value::as_array);
        assert!(sessions.is_none_or(Vec::is_empty));
    });
}

#[test]
fn an_ended_session_refuses_refresh_tokens() {
    run(users(with_refresh_tokens(7200)), async |client| {
        add_user(&client).await;
        let login = client.login(PASSWORD).await.body;
        change_session(&client, "expiresAt", "2020-01-01T00:00:00.000Z").await;
        let refreshed = refresh(&client, &login["refreshToken"]).await;
        assert_eq!(refreshed.status, StatusCode::FORBIDDEN);
        let refreshed = refresh(&client, &login["token"]).await;
        assert_eq!(refreshed.status, StatusCode::FORBIDDEN);
        assert!(stored_user(&client).await.text("email").is_some());
    });
}

#[test]
fn a_refresh_returns_only_readable_fields() {
    let restricted = text("restricted").save_to_jwt();
    let collection = users(Auth::default())
        .field(restricted.read_access(|_: FieldAccessArgs| false))
        .refresh(|args: RefreshHookArgs| {
            let token = args.req.headers.get("x-token")?.to_str().ok()?.to_owned();
            let mut user = args.user;
            user.insert("name".into(), user["restricted"].clone());
            Some(RefreshResult {
                refreshed_token: token,
                user: user.into(),
                ..RefreshResult::default()
            })
        });
    run(collection, async |client| {
        add_user(&client).await;
        change_user(&client, document! { "restricted": "value" }).await;
        let token = client.login(PASSWORD).await.body["token"].clone();
        let mut client = client.with_token(&token);
        let path = "/api/users/refresh-token";
        let refreshed = client.post(path, json!({})).await.body;
        for token in [&token, &refreshed["refreshedToken"]] {
            let claims = token.as_str().unwrap().split('.').nth(1).unwrap();
            let claims = URL_SAFE_NO_PAD.decode(claims).unwrap();
            let claims: Value = serde_json::from_slice(&claims).unwrap();
            assert_eq!(claims["restricted"], "value");
        }
        assert_eq!(refreshed["user"]["email"], "dev@example.com");
        assert_eq!(refreshed["user"].get("restricted"), None);

        client.headers.push(("x-token", "own".into()));
        let refreshed = client.post(path, json!({})).await.body;
        assert_eq!(refreshed["refreshedToken"], "own");
        assert_eq!(refreshed["user"]["name"], "value");
        assert_eq!(refreshed["user"].get("restricted"), None);
    });
}
