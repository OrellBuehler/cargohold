use cargohold::{
    AccessArgs, Auth, Body, Cms, Collection, Config, Create, Document, DocumentExt, Error, Find,
    LocalApi, Login, LoginHookArgs, Memory, Result, Value, document, handle, json, start, text,
};
use http::{Request, StatusCode, header::SET_COOKIE};

const PASSWORD: &str = "a long password";

struct Answer {
    status: StatusCode,
    cookie: String,
    body: Value,
}

struct Client {
    cms: Cms,
    headers: Vec<(&'static str, String)>,
}

impl Client {
    async fn send(&self, method: &str, path: &str, body: Value) -> Answer {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header("host", "localhost")
            .header("content-type", "application/json");
        for (name, value) in &self.headers {
            request = request.header(*name, value);
        }
        let request = request.body(Body::from(body.to_string())).unwrap();
        let response = handle(&self.cms, request).await;
        let status = response.status();
        let cookie = response.headers().get(SET_COOKIE);
        let cookie = cookie.map_or("", |cookie| cookie.to_str().unwrap()).into();
        let body = response.into_body().collect(usize::MAX).await.unwrap();
        Answer {
            status,
            cookie,
            body: serde_json::from_slice(&body).unwrap(),
        }
    }

    async fn post(&self, path: &str, body: Value) -> Answer {
        self.send("POST", path, body).await
    }

    async fn login(&self, password: &str) -> Answer {
        let body = json!({ "email": "Dev@Example.com ", "password": password });
        self.post("/api/users/login", body).await
    }

    async fn sees_users(&self) -> bool {
        let answer = self.send("GET", "/api/users", json!({})).await;
        answer.status == StatusCode::OK
    }

    fn with(&self, name: &'static str, value: String) -> Self {
        Self {
            cms: self.cms.clone(),
            headers: vec![(name, value)],
        }
    }

    fn with_token(&self, token: &Value) -> Self {
        self.with("authorization", format!("JWT {}", token.as_str().unwrap()))
    }
}

fn users(auth: Auth) -> Collection {
    let endpoints = cargohold_auth::endpoints(&auth);
    endpoints.into_iter().fold(
        Collection::new("users")
            .auth(auth)
            .read_access(|args: AccessArgs| args.user().is_some())
            .field(text("name")),
        Collection::endpoint,
    )
}

fn run<F: Future<Output = ()>>(collection: Collection, test: impl FnOnce(Client) -> F) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let mut config = Config::new("secret", Memory).collection(collection);
        config.settings.auth.password_hash_iterations = 100_000;
        let cms = start(config).await.unwrap();
        test(Client {
            cms,
            headers: Vec::new(),
        })
        .await;
    });
}

async fn add_user(client: &Client) -> Document {
    let data = document! { "email": "dev@example.com", "password": PASSWORD };
    let create = Create::new("users", data).override_access(true);
    client.cms.create(create).await.unwrap()
}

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
        let find = Find::new("users").override_access(true);
        let users = client
            .cms
            .find(find.show_hidden_fields(true))
            .await
            .unwrap();
        assert!(users.docs[0].text("lockUntil").is_some());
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
        let find = Find::new("users").override_access(true);
        let users = client
            .cms
            .find(find.show_hidden_fields(true))
            .await
            .unwrap();
        let sessions = users.docs[0].get("sessions").and_then(Value::as_array);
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
