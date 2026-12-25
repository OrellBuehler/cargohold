mod common;

use cargohold::{
    AccessArgs, ApiKeys, Auth, Collection, Config, Create, Document, DocumentExt, Endpoint,
    FieldAccessArgs, LocalApi, Memory, ReadHookArgs, Req, UpdateById, Value, document, json,
    json_response, relationship, text,
};
use cargohold_auth::{Keyring, RotateSecret, RotatedSecret, rotate_secret};
use http::StatusCode;

use crate::common::{Client, PASSWORD, change_user, run, run_config, stored_user, users};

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
fn only_admins_change_keys() {
    let open = users(with_keys(false)).update_access(|_: AccessArgs| true);
    run(open, async |client| {
        let id = add_user(&client, KEY).await["id"].clone();
        let path = format!("/api/users/{id}");
        let change = json!({ "apiKey": "short", "name": "Dev" });
        let answer = client.send("PATCH", &path, change.clone()).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert_eq!(answer.body["doc"]["name"], "Dev");
        assert!(with_key(&client, KEY).sees_users().await);

        let answer = with_key(&client, KEY).send("PATCH", &path, change).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert!(!with_key(&client, KEY).sees_users().await);
        assert!(with_key(&client, "short").sees_users().await);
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

#[test]
fn keys_move_to_a_new_secret() {
    run(users(with_keys(false)), async |client| {
        add_user(&client, KEY).await;
        let old = Keyring::new(["old secret"]).unwrap();
        let data = document! {
            "apiKey": old.encrypt(KEY).unwrap(), "apiKeyIndex": old.api_key_index(KEY).unwrap(),
        };
        change_user(&client, data).await;
        assert!(!with_key(&client, KEY).sees_users().await);

        let wrong = RotateSecret::new("wrong secret");
        rotate_secret(&client.cms, wrong).await.unwrap_err();
        let args = RotateSecret::new("old secret");
        for (dry_run, migrated, skipped) in [(true, 1, 0), (false, 1, 0), (false, 0, 1)] {
            let args = RotateSecret {
                dry_run,
                ..args.clone()
            };
            let result = rotate_secret(&client.cms, args).await.unwrap();
            assert_eq!(result, RotatedSecret { migrated, skipped });
        }
        assert!(with_key(&client, KEY).sees_users().await);
    });
}

#[test]
fn a_masked_key_shows_its_end_after_a_login() {
    run(users(with_keys(false)), async |client| {
        add_user(&client, KEY).await;
        change_user(&client, document! { "apiKeyLast4": "••••" }).await;
        assert!(with_key(&client, KEY).sees_users().await);
        assert_eq!(stored_user(&client).await["apiKeyLast4"], "cdef");
    });
}

#[test]
fn the_user_of_a_request_is_read_like_a_document() {
    let mut users = users(Auth {
        depth: 1,
        ..with_keys(false)
    })
    .field(text("restricted").read_access(|_: FieldAccessArgs| false))
    .field(relationship("team", "teams"))
    .after_read(|args: ReadHookArgs| {
        let mut doc = args.doc;
        let has_key = doc.contains_key("apiKey") || doc.contains_key("apiKeyIndex");
        doc.insert("hasKey".into(), has_key.into());
        doc
    });
    let whoami = async |req: Req| json_response(StatusCode::OK, &req.user);
    users = users.endpoint(Endpoint::get("/whoami", whoami));
    let teams = Collection::new("teams").field(text("name"));
    let config = Config::new("secret", Memory).collection(users);
    run_config(config.collection(teams), async |client| {
        let team = Create::new("teams", document! { "name": "Crew" }).override_access(true);
        let team = client.cms.create(team).await.unwrap();
        let data = document! {
            "email": "dev@example.com", "password": PASSWORD, "apiKey": KEY,
            "restricted": "value", "team": team["id"].clone(),
        };
        let create = Create::new("users", data).override_access(true);
        client.cms.create(create).await.unwrap();
        let client = with_key(&client, KEY);
        let user = client
            .send("GET", "/api/users/whoami", json!({}))
            .await
            .body;
        assert_eq!(user["hasKey"], false, "{user}");
        assert_eq!(user["restricted"], "value");
        assert_eq!(user["team"]["name"], "Crew");
        assert_eq!(user["_strategy"], "api-key");
    });
}
