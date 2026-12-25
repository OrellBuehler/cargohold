mod common;

use cargohold::{
    Auth, AuthStrategy, AuthStrategyArgs, AuthStrategyResult, Create, DisabledLocalStrategy, Find,
    Function, LocalApi, Result, Toggle, User, document, field, json,
};
use http::{HeaderMap, HeaderName, HeaderValue, StatusCode};

use crate::common::{PASSWORD, add_user, run, users};

async fn by_name(args: AuthStrategyArgs) -> Result<AuthStrategyResult> {
    let Some(name) = args.headers.get("x-name") else {
        return Ok(AuthStrategyResult::default());
    };
    let name = name.to_str().unwrap_or_default();
    let find = Find::new("users").filter(field("name").equals(name));
    let users = args.req.cms.find(find.override_access(true)).await?;
    let user = users.docs.into_iter().next().map(|mut user| {
        user.insert("collection".into(), "users".into());
        User::from(user)
    });
    let greeting = HeaderValue::from_static("hello");
    Ok(AuthStrategyResult {
        user,
        response_headers: Some(HeaderMap::from_iter([(
            HeaderName::from_static("x-greeting"),
            greeting,
        )])),
    })
}

#[test]
fn an_own_strategy_logs_in() {
    let auth = Auth {
        disable_local_strategy: Toggle::Enabled(DisabledLocalStrategy::default()),
        strategies: vec![AuthStrategy {
            name: "by-name".into(),
            authenticate: Function::new(by_name),
        }],
        ..Auth::default()
    };
    run(users(auth), async |client| {
        let data = document! { "email": "tester@example.com", "name": "Tester" };
        let create = Create::new("users", data).override_access(true);
        client.cms.create(create).await.unwrap();

        let me = client.send("GET", "/api/users/me", json!({})).await;
        assert_eq!(me.body["user"], json!(null), "{}", me.body);
        let known = client.with("x-name", "Tester".into());
        let me = known.send("GET", "/api/users/me", json!({})).await;
        assert_eq!(me.status, StatusCode::OK, "{}", me.body);
        assert_eq!(me.body["user"]["name"], "Tester");
        assert_eq!(me.body["user"]["_strategy"], "by-name");
        assert_eq!(me.headers["x-greeting"], "hello");
        assert!(known.sees_users().await);
    });
}

#[test]
fn me_returns_the_user_and_the_token() {
    run(users(Auth::default()), async |client| {
        add_user(&client).await;
        let login = client.login(PASSWORD).await;
        let client = client.with_token(&login.body["token"]);
        let me = client.send("GET", "/api/users/me", json!({})).await;
        assert_eq!(me.status, StatusCode::OK, "{}", me.body);
        assert_eq!(me.body["user"]["email"], "dev@example.com");
        assert_eq!(me.body["user"]["collection"], "users");
        assert_eq!(me.body["collection"], "users");
        assert_eq!(me.body["token"], login.body["token"]);
        assert_eq!(me.body["exp"], login.body["exp"]);
        for secret in ["salt", "hash"] {
            assert_eq!(me.body["user"].get(secret), None, "{secret}");
        }
        let path = "/api/users/me?select[name]=true";
        let me = client.send("GET", path, json!({})).await;
        assert_eq!(me.status, StatusCode::OK, "{}", me.body);
        assert_eq!(me.body["user"].get("email"), None);
        assert_eq!(me.body["user"]["collection"], "users");
    });
}
