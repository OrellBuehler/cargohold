mod common;

use cargohold::{
    AccessArgs, ApiKeys, Auth, Create, Document, DocumentExt, LocalApi, UpdateById, Value,
    document, json,
};
use http::StatusCode;

use crate::common::{Client, PASSWORD, run, stored_user, users};

const KEY: &str = "0123456789abcdef0123456789abcdef";

fn with_keys(reveal: bool) -> Auth {
    Auth {
        use_api_key: ApiKeys { reveal }.into(),
        ..Auth::default()
    }
}

async fn add_user(client: &Client, key: impl Into<Value>) -> Document {
    let data = document! {
        "email": "dev@example.com", "password": PASSWORD, "apiKey": key.into(),
    };
    let create = Create::new("users", data).override_access(true);
    client.cms.create(create).await.unwrap()
}

fn with_key(client: &Client, key: &str) -> Client {
    client.with("authorization", format!("users API-Key {key}"))
}

#[test]
fn keys_log_in_and_stay_hidden() {
    run(users(with_keys(false)), async |client| {
        let user = add_user(&client, KEY).await;
        assert_eq!(user["apiKeyLast4"], "cdef");
        assert!(!user.contains_key("apiKey") && !user.contains_key("apiKeyIndex"));
        let stored = stored_user(&client).await;
        assert!(stored.text("apiKey").unwrap().starts_with("v1:"));
        assert_eq!(stored.text("apiKeyIndex").unwrap().len(), 64);

        assert!(with_key(&client, KEY).sees_users().await);
        assert!(!with_key(&client, "0123").sees_users().await);

        let path = format!("/api/users/{}/api-key/reveal", user["id"]);
        let answer = with_key(&client, KEY).post(&path, json!({})).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
    });
}

#[test]
fn updates_keep_or_remove_the_key() {
    run(users(with_keys(false)), async |client| {
        let id = add_user(&client, KEY).await.id().unwrap();
        let update = async |data: Document| {
            let update = UpdateById::new("users", id.clone(), data).override_access(true);
            client.cms.update_by_id(update).await.unwrap()
        };
        let user = update(document! { "name": "Dev" }).await;
        assert_eq!(user["apiKeyLast4"], "cdef");
        assert!(with_key(&client, KEY).sees_users().await);

        let user = update(document! { "apiKey": "short" }).await;
        assert_eq!(user["apiKeyLast4"], "••••");
        assert!(!with_key(&client, KEY).sees_users().await);
        assert!(with_key(&client, "short").sees_users().await);

        update(document! { "apiKey": null }).await;
        assert!(!with_key(&client, "short").sees_users().await);
        let stored = stored_user(&client).await;
        for name in ["apiKey", "apiKeyIndex", "apiKeyLast4"] {
            assert!(stored.get(name).is_none_or(Value::is_null), "{name}");
        }
    });
}

#[test]
fn admins_reveal_keys() {
    run(users(with_keys(true)), async |client| {
        let id = add_user(&client, KEY).await["id"].clone();
        let path = format!("/api/users/{id}/api-key/reveal");
        let answer = client.post(&path, json!({})).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN);
        assert_eq!(answer.body, json!({ "error": "Forbidden" }));

        let admin = with_key(&client, KEY);
        let answer = admin.post(&path, json!({})).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert_eq!(answer.body, json!({ "apiKey": KEY }));
        let answer = admin.post("/api/users/999/api-key/reveal", json!({})).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
    });

    let locked = users(with_keys(true)).update_access(|_: AccessArgs| false);
    run(locked, async |client| {
        let id = add_user(&client, KEY).await["id"].clone();
        let path = format!("/api/users/{id}/api-key/reveal");
        let answer = with_key(&client, KEY).post(&path, json!({})).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN);
    });
}
