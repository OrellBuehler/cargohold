use std::{
    env,
    process::Command,
    sync::{Arc, Mutex},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use cargohold::{
    AccessArgs, ApiKeys, Auth, AuthStrategy, AuthStrategyArgs, BeforeDeleteArgs, Body, Cms,
    Collection, Config, Create, Document, DocumentExt, Error, FieldAccessArgs, Find, FindById,
    Function, Global, LocalApi, Memory, Req, Result, User, Value,
    db::{DbContext, FindOne, UpdateOne},
    document, field, handle, json,
    plugins::mcp::{
        AuthorizeMcpArgs, AuthorizedMcp, BuiltinOauth, ExchangeTokenArgs, ExternalOauth,
        IssueTokenArgs, McpAccessArgs, McpOptions, McpTool, OauthTokenArgs, OauthTokens,
        RefreshTokenArgs, ToolArgs, ToolResponse, mcp_plugin,
    },
    relationship, start, text,
};
use http::{HeaderMap, Request, StatusCode};
use sha2::{Digest, Sha256};
use url::{Url, form_urlencoded};

const EMAIL: &str = "dev@example.com";
const PASSWORD: &str = "a long password";
const API_KEY: &str = "11111111-2222-4333-8444-555555555555";
const LIMITED_KEY: &str = "11111111-2222-4333-8444-666666666666";
const CLIENT_ADDRESS: &str = "http://localhost:33418/callback";
const SITE: &str = "http://localhost:3000";

type Headers<'a> = &'a [(&'a str, &'a str)];

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Answer {
    fn header(&self, name: &str) -> &str {
        let value = self.headers.get(name);
        value.map_or("", |value| value.to_str().unwrap())
    }
}

struct Site {
    cms: Cms,
}

impl Site {
    async fn new(options: McpOptions) -> Self {
        Self::with(options, |config| config).await
    }

    async fn with(options: McpOptions, change: impl FnOnce(Config) -> Config) -> Self {
        let users = Collection::new("users")
            .auth(Auth {
                use_api_key: ApiKeys::default().into(),
                ..Auth::default()
            })
            .field(text("name"))
            .field(
                text("secret")
                    .create_access(|_: FieldAccessArgs| false)
                    .update_access(|_: FieldAccessArgs| false),
            );
        let posts = Collection::new("posts")
            .trash(true)
            .field(text("title"))
            .field(relationship("author", "users"))
            .before_delete(async |args: BeforeDeleteArgs| {
                let find = FindById::new("posts", args.id).override_access(true);
                let post = args
                    .req
                    .cms
                    .find_by_id(find.trash(true).req(&args.req))
                    .await?;
                match post.as_ref().and_then(|post| post.text("title")) {
                    Some("kept") => Err(Error::api("Refused by a hook", StatusCode::BAD_REQUEST)),
                    _ => Ok(()),
                }
            });
        let pages = Collection::new("pages")
            .field(text("title"))
            .create_access(|_: AccessArgs| false)
            .read_access(|_: AccessArgs| false)
            .update_access(|_: AccessArgs| false);
        let settings = Global::new("settings")
            .field(text("name"))
            .field(text("contact").update_access(|_: FieldAccessArgs| false))
            .field(relationship("owner", "users"));
        let mut config = Config::new("secret", Memory)
            .collections([users, posts, pages])
            .global(settings);
        config.settings.auth.password_hash_iterations = 100_000;
        let config = change(config).plugin(mcp_plugin(options));
        let cms = start(config).await.unwrap();
        for (email, key) in [(EMAIL, API_KEY), ("limited@example.com", LIMITED_KEY)] {
            let data = document! {
                "apiKey": key,
                "email": email,
                "enableAPIKey": true,
                "name": "Dev",
                "password": PASSWORD,
            };
            let create = Create::new("users", data).override_access(true);
            cms.create(create).await.unwrap();
        }
        Self { cms }
    }

    async fn send(&self, method: &str, path: &str, headers: Headers<'_>, body: String) -> Answer {
        let mut request = Request::builder()
            .method(method)
            .uri(format!("{SITE}{path}"))
            .header("host", "localhost:3000");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = handle(&self.cms, request.body(Body::from(body)).unwrap()).await;
        let (parts, body) = response.into_parts();
        let body = body.collect(usize::MAX).await.unwrap();
        Answer {
            status: parts.status,
            headers: parts.headers,
            body: serde_json::from_slice(&body).unwrap_or_default(),
        }
    }

    async fn get(&self, path: &str, headers: Headers<'_>) -> Answer {
        self.send("GET", path, headers, String::new()).await
    }

    async fn form(&self, path: &str, headers: Headers<'_>, params: Headers<'_>) -> Answer {
        let kind = ("content-type", "application/x-www-form-urlencoded");
        self.send("POST", path, &[headers, &[kind]].concat(), encode(params))
            .await
    }

    async fn rpc(&self, path: &str, headers: Headers<'_>, method: &str, params: Value) -> Answer {
        let common = [
            ("accept", "application/json, text/event-stream"),
            ("content-type", "application/json"),
        ];
        let body = json!({ "id": 1, "jsonrpc": "2.0", "method": method, "params": params });
        let headers = [headers, &common].concat();
        self.send("POST", path, &headers, body.to_string()).await
    }

    async fn tools(&self, authorization: &str) -> Answer {
        let headers = [("authorization", authorization)];
        self.rpc("/api/mcp", &headers, "tools/list", json!({}))
            .await
    }

    async fn call_at(&self, path: &str, name: &str, arguments: Value) -> Value {
        let key = format!("users API-Key {API_KEY}");
        let params = json!({ "name": name, "arguments": arguments });
        let headers = [("authorization", key.as_str())];
        let answer = self.rpc(path, &headers, "tools/call", params).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        answer.body["result"].clone()
    }

    async fn call(&self, name: &str, arguments: Value) -> Value {
        self.call_at("/api/mcp", name, arguments).await
    }

    async fn login(&self) -> String {
        let headers = [("content-type", "application/json")];
        let body = json!({ "email": EMAIL, "password": PASSWORD }).to_string();
        let answer = self.send("POST", "/api/users/login", &headers, body).await;
        answer.body["token"].as_str().unwrap().into()
    }

    async fn browser(&self) -> [(&'static str, String); 2] {
        let cookie = format!("payload-token={}", self.login().await);
        [("cookie", cookie), ("sec-fetch-site", "same-origin".into())]
    }

    async fn register(&self, address: &str) -> Answer {
        let body = json!({ "client_name": "Test client", "redirect_uris": [address] });
        let path = "/api/mcp/oauth/register";
        self.send("POST", path, &[], body.to_string()).await
    }

    async fn client(&self) -> String {
        let answer = self.register(CLIENT_ADDRESS).await;
        assert_eq!(answer.status, StatusCode::CREATED);
        answer.body["client_id"].as_str().unwrap().into()
    }

    async fn consent(&self, headers: Headers<'_>, query: &str) -> String {
        let path = format!("/api/mcp/oauth/authorize?{query}");
        let answer = self.get(&path, headers).await;
        let address = answer.header("location");
        assert!(address.starts_with("/admin/mcp/authorize?consent="));
        param(&format!("{SITE}{address}"), "consent").unwrap()
    }

    async fn allow(&self, consent: &str, headers: Headers<'_>) -> Answer {
        let params = [("consent", consent), ("decision", "allow")];
        self.form("/api/mcp/oauth/authorize", headers, &params)
            .await
    }

    async fn token(&self, params: Headers<'_>) -> Answer {
        self.form("/api/mcp/oauth/token", &[], params).await
    }

    async fn code(&self, client_id: &str, verifier: &str) -> String {
        let browser = self.browser().await;
        let browser = borrow(&browser);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier));
        let query = sign_in_query(client_id, &challenge);
        let consent = self.consent(&browser, &query).await;
        let answer = self.allow(&consent, &browser).await;
        let address = answer.header("location");
        assert!(address.starts_with(CLIENT_ADDRESS));
        assert_eq!(
            param(address, "iss").unwrap(),
            format!("{SITE}/api/mcp/oauth")
        );
        assert_eq!(param(address, "state").unwrap(), "state of the client");
        param(address, "code").unwrap()
    }

    async fn sign_in(&self) -> (String, Value) {
        let client_id = self.client().await;
        let code = self.code(&client_id, "a verifier").await;
        let answer = self
            .token(&[
                ("client_id", &client_id),
                ("code", &code),
                ("code_verifier", "a verifier"),
                ("grant_type", "authorization_code"),
                ("redirect_uri", CLIENT_ADDRESS),
            ])
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert_eq!(answer.header("cache-control"), "no-store");
        (client_id, answer.body)
    }

    async fn refresh(&self, client_id: &str, token: &Value) -> Answer {
        self.token(&[
            ("client_id", client_id),
            ("grant_type", "refresh_token"),
            ("refresh_token", token.as_str().unwrap()),
        ])
        .await
    }

    async fn stored_user(&self) -> Document {
        let find = FindOne::new("users").filter(field("email").equals(EMAIL));
        let user = self.cms.db.find_one(&DbContext::default(), find).await;
        user.unwrap().unwrap()
    }
}

fn borrow<'a>(headers: &'a [(&'a str, String)]) -> Vec<(&'a str, &'a str)> {
    let headers = headers.iter();
    headers
        .map(|(name, value)| (*name, value.as_str()))
        .collect()
}

fn encode(params: Headers<'_>) -> String {
    form_urlencoded::Serializer::new(String::new())
        .extend_pairs(params)
        .finish()
}

fn param(address: &str, name: &str) -> Option<String> {
    let address = Url::parse(address).unwrap();
    let mut pairs = address.query_pairs();
    let (_, value) = pairs.find(|(key, _)| key == name)?;
    Some(value.into_owned())
}

fn sign_in_query(client_id: &str, challenge: &str) -> String {
    encode(&[
        ("client_id", client_id),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("redirect_uri", CLIENT_ADDRESS),
        ("response_type", "code"),
        ("state", "state of the client"),
    ])
}

fn bearer(token: &Value) -> String {
    format!("Bearer {}", token.as_str().unwrap())
}

fn text_of(result: &Value) -> &str {
    result["content"][0]["text"].as_str().unwrap()
}

fn external(servers: &'static [&str]) -> ExternalOauth {
    ExternalOauth::new().authorization_servers(move |_: Req| {
        servers
            .iter()
            .map(|&server| server.to_owned())
            .collect::<Vec<_>>()
    })
}

async fn user_for(args: OauthTokenArgs, token: &'static str) -> Result<Option<User>> {
    let find = FindOne::new("users").filter(field("email").equals(EMAIL));
    let user = args
        .req
        .cms
        .db
        .find_one(&DbContext::default(), find)
        .await?;
    let user = user.filter(|_| args.token == token);
    Ok(user.map(|user| User::new("users", user)))
}

fn is_dev(args: &McpAccessArgs) -> bool {
    let user = args.req.user.as_ref();
    user.is_some_and(|user| user.text("email") == Some(EMAIL))
}

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

fn counted_strategy(seen: &Arc<Mutex<Vec<Value>>>) -> AuthStrategy {
    let seen = seen.clone();
    AuthStrategy {
        name: "counted".into(),
        authenticate: Function::new(move |args: AuthStrategyArgs| {
            let mcp = args.req.context.get("mcp").unwrap_or_default();
            seen.lock().unwrap().push(mcp["resource"].clone());
            None::<User>
        }),
    }
}

#[test]
fn only_allowed_users_can_use_mcp() {
    let seen = Arc::<Mutex<Vec<bool>>>::default();
    let own = seen.clone();
    let access = move |args: McpAccessArgs| {
        let permissions = args.permissions.as_ref().unwrap();
        own.lock().unwrap().push(permissions.can_access_admin);
        is_dev(&args)
    };
    run(async {
        let site = Site::new(McpOptions::new().access(access)).await;
        let denied = site.tools(&format!("users API-Key {LIMITED_KEY}")).await;
        assert_eq!(denied.status, StatusCode::FORBIDDEN);
        assert_eq!(
            denied.body["errors"][0]["message"],
            "You are not allowed to perform this action."
        );
        let allowed = site.tools(&format!("users API-Key {API_KEY}")).await;
        assert_eq!(allowed.status, StatusCode::OK);
        assert_eq!(*seen.lock().unwrap(), [true, true]);
    });
}

#[test]
fn strategies_run_once_and_know_the_resource() {
    let seen = Arc::<Mutex<Vec<Value>>>::default();
    let strategy = counted_strategy(&seen);
    let oauth = external(&["https://auth.example.com"])
        .resource(|_: Req| "https://mcp.example.com/api/mcp".into());
    run(async {
        let options = McpOptions::new().oauth(oauth);
        let site = Site::with(options, |mut config| {
            if let Some(auth) = config.collections[0].auth.get_mut() {
                auth.strategies.push(strategy);
            }
            config
        })
        .await;
        let answer = site.tools("Bearer unknown").await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
        assert_eq!(*seen.lock().unwrap(), ["https://mcp.example.com/api/mcp"]);
    });
}

#[test]
fn arguments_reach_the_operations() {
    run(async {
        let site = Site::new(McpOptions::new()).await;
        let author = site.stored_user().await["id"].clone();
        let post = |title: &str| json!({ "data": { "author": author, "title": title } });
        let documents = json!([post("one"), post("two"), post("kept")]);
        let args = json!({ "slug": "posts", "documents": documents });
        let created = site.call("createDocuments", args).await;
        assert_eq!(created["isError"], false, "{created}");
        let find = async |extra: Value| {
            let mut args = json!({ "slug": "posts", "sort": "title" });
            args.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            site.call("findDocuments", args).await
        };

        let populate = json!({ "users": { "email": true } });
        let page =
            json!({ "depth": 1, "limit": 1, "page": 1, "pagination": false, "populate": populate });
        let found = text_of(&find(page).await).to_owned();
        assert!(found.contains(&format!("\"email\":\"{EMAIL}\"")), "{found}");
        assert!(!found.contains("\"name\":\"Dev\""), "{found}");
        assert!(found.contains("Total: 1 documents"), "{found}");

        let one = site.cms.find(Find::new("posts").override_access(true));
        let one = one.await.unwrap();
        let one = one
            .docs
            .iter()
            .find(|post| post.text("title") == Some("one"));
        let id = one.unwrap()["id"].clone();
        let trashed = json!({ "slug": "posts", "id": id, "trash": true, "data": { "deletedAt": "2026-01-01T00:00:00.000Z" } });
        let trashed = site.call("updateDocument", trashed).await;
        assert!(
            text_of(&trashed).contains("updated successfully"),
            "{trashed}"
        );
        let by_id = json!({ "depth": 1, "id": id, "populate": populate });
        assert!(text_of(&find(by_id.clone()).await).contains("not found"));
        let mut by_id = by_id;
        by_id["trash"] = true.into();
        let found = find(by_id).await;
        assert!(text_of(&found).contains(EMAIL), "{found}");
        assert!(!text_of(&found).contains("\"name\":\"Dev\""), "{found}");
        assert!(text_of(&find(json!({})).await).contains("Total: 2 documents"));
        let all = find(json!({ "trash": true })).await;
        assert!(text_of(&all).contains("Total: 3 documents"), "{all}");

        let delete = json!({ "slug": "posts", "id": id });
        let deleted = site.call("deleteDocuments", delete.clone()).await;
        assert_eq!(deleted["isError"], true, "{deleted}");
        let mut delete = delete;
        delete["trash"] = true.into();
        let deleted = site.call("deleteDocuments", delete).await;
        assert!(
            text_of(&deleted).contains("deleted successfully"),
            "{deleted}"
        );

        let owner = json!({ "slug": "settings", "data": { "name": "Site", "owner": author } });
        site.call("updateGlobal", owner).await;
        let args = json!({ "slug": "settings", "depth": 1, "populate": populate });
        let global = site.call("findGlobal", args).await;
        assert!(text_of(&global).contains(EMAIL), "{global}");
        assert!(!text_of(&global).contains("\"name\":\"Dev\""), "{global}");
    });
}

#[test]
fn refused_deletes_are_errors() {
    run(async {
        let site = Site::new(McpOptions::new()).await;
        let documents = json!([{ "data": { "title": "gone" } }, { "data": { "title": "kept" } }]);
        let args = json!({ "slug": "posts", "documents": documents });
        site.call("createDocuments", args).await;
        let every = json!({ "slug": "posts", "where": { "title": { "exists": true } } });
        let deleted = site.call("deleteDocuments", every).await;
        assert_eq!(deleted["isError"], true, "{deleted}");
        assert!(text_of(&deleted).contains("Deleted: 1 documents\nErrors: 1"));

        let find = Find::new("posts").override_access(true);
        let id = site.cms.find(find).await.unwrap().docs[0]["id"].clone();
        let one = json!({ "slug": "posts", "id": id });
        let deleted = site.call("deleteDocuments", one).await;
        assert_eq!(deleted["isError"], true, "{deleted}");
        assert!(text_of(&deleted).starts_with("Error deleting document"));
    });
}

#[test]
fn access_can_only_be_overridden_in_development() {
    const NAME: &str = "access_can_only_be_overridden_in_development";
    let is_development = env::var("NODE_ENV").is_ok_and(|mode| mode == "development");
    if !is_development {
        run(async {
            let site = Site::new(McpOptions::new()).await;
            let key = format!("users API-Key {API_KEY}");
            let headers = [("authorization", key.as_str())];
            let path = "/api/mcp?overrideAccess=true";
            let answer = site.rpc(path, &headers, "tools/list", json!({})).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        });
        let own = Command::new(env::current_exe().unwrap())
            .args([NAME, "--exact"])
            .env("NODE_ENV", "development")
            .output()
            .unwrap();
        let output = String::from_utf8_lossy(&own.stdout);
        assert!(own.status.success(), "{output}");
        assert!(output.contains("1 passed"), "{output}");
        return;
    }

    run(async {
        let site = Site::new(McpOptions::new()).await;
        let plain = async |name: &str, args: Value| site.call(name, args).await;
        let overridden = async |name: &str, args: Value| {
            let path = "/api/mcp?overrideAccess=true";
            site.call_at(path, name, args).await
        };
        let users = json!({ "slug": "users" });
        let own = plain("getCollectionSchema", users.clone()).await;
        let own = &own["structuredContent"]["schema"]["properties"];
        assert!(own["name"].is_object() && own["secret"].is_null(), "{own}");
        let all = overridden("getCollectionSchema", users).await;
        let all = &all["structuredContent"]["schema"]["properties"];
        assert!(all["secret"].is_object(), "{all}");

        let pages = json!({ "slug": "pages" });
        let own = plain("getCollectionSchema", pages.clone()).await;
        assert_eq!(own["isError"], true);
        let message =
            "MCP access to \"getCollectionSchema\" is not enabled for collection \"pages\"";
        assert!(text_of(&own).contains(message), "{own}");
        let all = overridden("getCollectionSchema", pages).await;
        assert!(all["structuredContent"]["schema"]["properties"]["title"].is_object());

        let settings = json!({ "slug": "settings" });
        let own = plain("getGlobalSchema", settings.clone()).await;
        let own = &own["structuredContent"]["schema"]["properties"];
        assert!(own["name"].is_object() && own["contact"].is_null(), "{own}");
        let all = overridden("getGlobalSchema", settings).await;
        let all = &all["structuredContent"]["schema"]["properties"];
        assert!(all["contact"].is_object(), "{all}");

        let own = plain("getConfigInfo", json!({})).await;
        assert!(!text_of(&own).contains("pages"), "{own}");
        let all = overridden("getConfigInfo", json!({})).await;
        assert!(text_of(&all).contains("pages"), "{all}");
        assert!(text_of(&all).contains("Globals: settings"), "{all}");

        let site = Site::new(McpOptions::new().access(|_: McpAccessArgs| false)).await;
        let key = format!("users API-Key {API_KEY}");
        assert_eq!(site.tools(&key).await.status, StatusCode::FORBIDDEN);
        let all = site.call_at("/api/mcp?overrideAccess=true", "getConfigInfo", json!({}));
        assert!(text_of(&all.await).contains("pages"));
    });
}

#[test]
fn an_app_can_authorize_requests_itself() {
    let options = McpOptions::new()
        .access(|_: McpAccessArgs| false)
        .oauth(false)
        .override_get_authorized_mcp(|args: AuthorizeMcpArgs| AuthorizedMcp {
            items: args.items,
            override_access: args.override_access,
            user: None,
        });
    run(async {
        let site = Site::new(options).await;
        let answer = site.rpc("/api/mcp", &[], "tools/list", json!({})).await;
        assert_eq!(answer.status, StatusCode::OK);
    });
}

#[test]
fn requests_without_a_user_are_challenged() {
    let never = |args: McpAccessArgs| args.req.user.as_ref().unwrap().text("email") == Some(EMAIL);
    let handler = |_: ToolArgs| ToolResponse::text("never");
    let tool = McpTool::new()
        .description("Expects a user".to_owned())
        .access(never)
        .handler(handler);
    let options = McpOptions::new()
        .access(never)
        .oauth(external(&["https://auth.example.com"]))
        .tool("own", tool);
    run(async {
        let site = Site::new(options).await;
        let challenge = format!(
            "Bearer error=\"invalid_token\", error_description=\"Unauthorized, you must be logged in to make this request.\", resource_metadata=\"{SITE}/api/mcp/oauth-protected-resource\""
        );
        let answers = [
            site.rpc("/api/mcp", &[], "tools/list", json!({})).await,
            site.tools("Bearer invalid-token").await,
            site.get("/api/mcp", &[]).await,
        ];
        for answer in answers {
            assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
            assert_eq!(answer.header("www-authenticate"), challenge);
            assert_eq!(
                answer.header("access-control-expose-headers"),
                "WWW-Authenticate"
            );
        }
        let metadata = site.get("/api/mcp/oauth-protected-resource", &[]).await;
        assert_eq!(metadata.header("access-control-allow-origin"), "*");
        let expected = json!({
            "authorization_servers": ["https://auth.example.com"],
            "bearer_methods_supported": ["header"],
            "resource": format!("{SITE}/api/mcp"),
        });
        assert_eq!(metadata.body, expected);
        let answer = site.get("/api/mcp/oauth/authorize", &[]).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND);
    });
}

#[test]
fn login_tokens_work_and_get_requests_are_refused() {
    run(async {
        let site = Site::new(McpOptions::new()).await;
        let token = format!("Bearer {}", site.login().await);
        assert_eq!(site.tools(&token).await.status, StatusCode::OK);
        let answer = site.get("/api/mcp", &[("authorization", &token)]).await;
        assert_eq!(answer.status, StatusCode::METHOD_NOT_ALLOWED);
    });
}

#[test]
fn the_metadata_follows_the_request() {
    let host = |req: Req| req.headers["x-forwarded-host"].to_str().unwrap().to_owned();
    let resource = move |req: Req| format!("https://{}/api/mcp", host(req));
    let headers = [("x-forwarded-host", "mcp.example.com")];
    run(async {
        let oauth = ExternalOauth::new()
            .authorization_servers(move |req: Req| vec![format!("https://{}/issuer/", host(req))])
            .resource(resource)
            .scopes(["openid", "email"]);
        let site = Site::new(McpOptions::new().oauth(oauth)).await;
        let answer = site
            .rpc("/api/mcp", &headers, "tools/list", json!({}))
            .await;
        let challenge = answer.header("www-authenticate");
        let metadata = "https://mcp.example.com/api/mcp/oauth-protected-resource";
        assert!(challenge.contains(&format!("resource_metadata=\"{metadata}\"")));
        assert!(challenge.contains("scope=\"openid email\""));
        let metadata = site
            .get("/api/mcp/oauth-protected-resource", &headers)
            .await
            .body;
        assert_eq!(metadata["resource"], "https://mcp.example.com/api/mcp");
        assert_eq!(metadata["scopes_supported"], json!(["openid", "email"]));
        assert_eq!(
            metadata["authorization_servers"],
            json!(["https://mcp.example.com/issuer/"])
        );

        let oauth = BuiltinOauth::new().resource(resource);
        let site = Site::new(McpOptions::new().oauth(oauth)).await;
        let issuer = "https://mcp.example.com/api/mcp/oauth";
        let metadata = site.get("/api/mcp/oauth-protected-resource", &headers);
        assert_eq!(
            metadata.await.body["authorization_servers"],
            json!([issuer])
        );
        let path = "/api/mcp/oauth/.well-known/openid-configuration";
        let discovery = site.get(path, &headers).await.body;
        assert_eq!(discovery["issuer"], issuer);
        assert_eq!(discovery["token_endpoint"], format!("{issuer}/token"));
    });
}

#[test]
fn addresses_include_the_base_path() {
    run(async {
        let site = Site::with(McpOptions::new(), |mut config| {
            config.settings.base_path = "/cms".into();
            config
        })
        .await;
        let metadata = site.get("/cms/api/mcp/oauth-protected-resource", &[]).await;
        assert_eq!(metadata.body["resource"], format!("{SITE}/cms/api/mcp"));
    });
}

#[test]
fn an_app_can_check_tokens_itself() {
    let seen = Arc::<Mutex<Vec<String>>>::default();
    let own = seen.clone();
    let oauth = BuiltinOauth::new().authenticate(move |args: OauthTokenArgs| {
        own.lock().unwrap().push(args.token.clone());
        user_for(args, "opaque-token")
    });
    run(async {
        let site = Site::new(McpOptions::new().oauth(oauth)).await;
        assert_eq!(
            site.tools("Bearer opaque-token").await.status,
            StatusCode::OK
        );
        let answer = site.tools("Bearer unknown-token").await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
        let login = format!("Bearer {}", site.login().await);
        assert_eq!(site.tools(&login).await.status, StatusCode::OK);
        let answer = site.tools("users API-Key wrong").await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
        assert_eq!(*seen.lock().unwrap(), ["opaque-token", "unknown-token"]);
    });
}

#[test]
fn clients_sign_in_through_the_admin_login() {
    run(async {
        let site = Site::new(McpOptions::new()).await;
        let (client_id, tokens) = site.sign_in().await;
        assert_eq!(tokens["token_type"], "Bearer");
        let access = bearer(&tokens["access_token"]);
        assert_eq!(site.tools(&access).await.status, StatusCode::OK);

        let sessions = site.stored_user().await["sessions"].clone();
        let session = sessions
            .as_array()
            .unwrap()
            .iter()
            .find(|session| session["type"] == "mcp");
        let session = session.unwrap();
        assert_eq!(session["label"], "Test client");
        assert_eq!(
            session["metadata"],
            json!({ "redirectHost": "localhost:33418" })
        );

        for scheme in ["JWT", "Bearer"] {
            let token = tokens["access_token"].as_str().unwrap();
            let token = format!("{scheme} {token}");
            let me = site
                .get("/api/users/me", &[("authorization", &token)])
                .await;
            assert_eq!(me.body["user"], Value::Null);
        }

        let query = sign_in_query(&client_id, "challenge");
        let browser = site.browser().await;
        let consent = site.consent(&borrow(&browser), &query).await;
        let cookie = tokens["access_token"].as_str().unwrap();
        let cookie = format!("payload-token={cookie}");
        let own: [Headers<'_>; 2] = [
            &[("authorization", &access)],
            &[("cookie", &cookie), ("sec-fetch-site", "same-origin")],
        ];
        for headers in own {
            let path = format!("/api/mcp/oauth/authorize?{query}");
            let answer = site.get(&path, headers).await;
            assert!(answer.header("location").starts_with("/admin/login?"));
            let answer = site.allow(&consent, headers).await;
            assert_eq!(
                answer.header("location"),
                "/admin/mcp/authorize?error=expired"
            );
        }
    });
}

#[test]
fn only_the_client_that_started_gets_tokens() {
    run(async {
        let site = Site::new(McpOptions::new()).await;
        let (client_id, other) = (site.client().await, site.client().await);
        let code = site.code(&client_id, "a verifier").await;
        let redeem = async |client_id: &str, verifier: &str, address: &str| {
            let params = [
                ("client_id", client_id),
                ("code", &code),
                ("code_verifier", verifier),
                ("grant_type", "authorization_code"),
                ("redirect_uri", address),
            ];
            site.token(&params).await
        };
        for (client_id, verifier, address) in [
            (&client_id, "wrong", CLIENT_ADDRESS),
            (&other, "a verifier", CLIENT_ADDRESS),
            (&client_id, "a verifier", "http://localhost:1/callback"),
        ] {
            let answer = redeem(client_id, verifier, address).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST);
            assert_eq!(answer.body, json!({ "error": "invalid_grant" }));
        }
        let answer = redeem(&client_id, "a verifier", CLIENT_ADDRESS).await;
        assert_eq!(answer.status, StatusCode::OK);
        let again = redeem(&client_id, "a verifier", CLIENT_ADDRESS).await;
        assert_eq!(again.status, StatusCode::BAD_REQUEST);
    });
}

#[test]
fn a_used_refresh_token_signs_the_client_out() {
    run(async {
        let site = Site::new(McpOptions::new()).await;
        let (client_id, tokens) = site.sign_in().await;
        let used = &tokens["refresh_token"];
        let answer = site.refresh("another-client", used).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);

        let refreshed = site.refresh(&client_id, used).await.body;
        assert_ne!(refreshed["refresh_token"], *used);
        let access = bearer(&refreshed["access_token"]);
        assert_eq!(site.tools(&access).await.status, StatusCode::OK);
        let answer = site.refresh(&client_id, used).await;
        assert_eq!(answer.status, StatusCode::OK);

        let user = site.stored_user().await;
        let mut sessions = user["sessions"].clone();
        for session in sessions.as_array_mut().unwrap() {
            session["refreshedAt"] = "2020-01-01T00:00:00.000Z".into();
        }
        let update = document! { "sessions": sessions };
        let update = UpdateOne::new("users", update).id(user.id().unwrap());
        let context = DbContext::default();
        site.cms.db.update_one(&context, update).await.unwrap();

        for token in [used, &refreshed["refresh_token"]] {
            let answer = site.refresh(&client_id, token).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        }
        assert_eq!(site.tools(&access).await.status, StatusCode::UNAUTHORIZED);
    });
}

#[test]
fn users_without_access_cannot_allow_clients() {
    let is_allowed = Arc::new(Mutex::new(true));
    let own = is_allowed.clone();
    let access = move |_: McpAccessArgs| *own.lock().unwrap();
    run(async {
        let site = Site::new(McpOptions::new().access(access)).await;
        let query = sign_in_query(&site.client().await, "challenge");
        let browser = site.browser().await;
        let browser = borrow(&browser);
        let consent = site.consent(&browser, &query).await;
        *is_allowed.lock().unwrap() = false;
        let path = format!("/api/mcp/oauth/authorize?{query}");
        for answer in [
            site.get(&path, &browser).await,
            site.allow(&consent, &browser).await,
        ] {
            assert_eq!(
                answer.header("location"),
                "/admin/mcp/authorize?error=forbidden"
            );
        }
    });
}

#[test]
fn sign_ins_are_checked_before_anyone_is_sent_away() {
    run(async {
        let site = Site::new(McpOptions::new()).await;
        let client_id = site.client().await;
        let broken = encode(&[
            ("client_id", &client_id),
            ("redirect_uri", CLIENT_ADDRESS),
            ("response_type", "token"),
        ]);
        let foreign = encode(&[
            ("client_id", &client_id),
            ("code_challenge", "challenge"),
            ("code_challenge_method", "S256"),
            ("redirect_uri", "https://example.com/callback"),
            ("response_type", "code"),
        ]);
        for query in [broken, foreign] {
            let path = format!("/api/mcp/oauth/authorize?{query}");
            let answer = site.get(&path, &[]).await;
            assert_eq!(
                answer.header("location"),
                "/admin/mcp/authorize?error=invalid-link"
            );
        }

        let query = sign_in_query(&client_id, "challenge");
        let path = format!("/api/mcp/oauth/authorize?{query}");
        let answer = site.get(&path, &[]).await;
        assert_eq!(answer.status, StatusCode::FOUND);
        let login = param(&format!("{SITE}{}", answer.header("location")), "redirect");
        assert!(answer.header("location").starts_with("/admin/login?"));
        assert_eq!(login.unwrap(), path);
    });
}

#[test]
fn an_allow_click_inside_a_frame_is_refused() {
    run(async {
        let site = Site::new(McpOptions::new()).await;
        let query = sign_in_query(&site.client().await, "challenge");
        let browser = site.browser().await;
        let browser = borrow(&browser);
        let consent = site.consent(&browser, &query).await;
        for (name, value) in [
            ("sec-fetch-dest", "iframe"),
            ("sec-fetch-dest", "object"),
            ("sec-fetch-site", "cross-site"),
        ] {
            let mut headers = browser.clone();
            headers.retain(|(own, _)| *own != name);
            headers.push((name, value));
            let answer = site.allow(&consent, &headers).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN);
        }
        let headers = [&browser[..], &[("sec-fetch-dest", "document")]].concat();
        let answer = site.allow(&consent, &headers).await;
        assert!(param(answer.header("location"), "code").is_some());

        let path = "/api/mcp/oauth/authorize";
        let params = [("consent", consent.as_str()), ("decision", "deny")];
        let answer = site.form(path, &browser, &params).await;
        let address = answer.header("location");
        assert_eq!(param(address, "error").unwrap(), "access_denied");
    });
}

#[test]
fn clients_register_addresses_that_keep_the_code_private() {
    run(async {
        let site = Site::new(McpOptions::new()).await;
        for (address, status) in [
            ("https://example.com/callback", StatusCode::CREATED),
            ("cursor://anysphere.cursor/callback", StatusCode::CREATED),
            ("http://example.com/callback", StatusCode::BAD_REQUEST),
            ("javascript:alert(1)", StatusCode::BAD_REQUEST),
        ] {
            assert_eq!(site.register(address).await.status, status, "{address}");
        }
    });
}

#[test]
fn tokens_of_another_service_can_be_traded() {
    const EXCHANGE: &str = "urn:ietf:params:oauth:grant-type:token-exchange";
    const ACCESS_TOKEN: &str = "urn:ietf:params:oauth:token-type:access_token";
    let tokens = || OauthTokens {
        access_token: "exchanged-access-token".into(),
        expires_in: None,
        refresh_token: Some("exchanged-refresh".into()),
    };
    let seen = Arc::<Mutex<Vec<(String, String)>>>::default();
    let own = seen.clone();
    let oauth = BuiltinOauth::new()
        .authenticate(|args: OauthTokenArgs| user_for(args, "exchanged-access-token"))
        .exchange_token(move |args: ExchangeTokenArgs| {
            let call = (args.client_name, args.subject_token_type);
            own.lock().unwrap().push(call);
            (args.subject_token == "token-from-another-service").then(tokens)
        })
        .issue_token(move |_: IssueTokenArgs| tokens())
        .refresh_token(move |args: RefreshTokenArgs| {
            (args.refresh_token == "exchanged-refresh").then(tokens)
        });
    let discovery = "/api/mcp/oauth/.well-known/openid-configuration";
    run(async {
        let site = Site::new(McpOptions::new()).await;
        let known = site.get(discovery, &[]).await.body;
        let default = json!(["authorization_code", "refresh_token"]);
        assert_eq!(known["grant_types_supported"], default);
        let client_id = site.client().await;
        let params = [
            ("client_id", client_id.as_str()),
            ("grant_type", EXCHANGE),
            ("subject_token", "token-from-another-service"),
            ("subject_token_type", ACCESS_TOKEN),
        ];
        let answer = site.token(&params).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert_eq!(answer.body, json!({ "error": "unsupported_grant_type" }));

        let site = Site::new(McpOptions::new().oauth(oauth)).await;
        let known = site.get(discovery, &[]).await.body;
        let types = json!(["authorization_code", "refresh_token", EXCHANGE]);
        assert_eq!(known["grant_types_supported"], types);
        let resource = format!("{SITE}/api/mcp");
        let id_token = "urn:ietf:params:oauth:token-type:id_token";
        let refused: [(Headers<'_>, &str); 6] = [
            (&[("subject_token", "unknown")], "invalid_request"),
            (&[("actor_token", "invalid")], "invalid_request"),
            (
                &[("resource", "https://other.example.com/api/mcp")],
                "invalid_target",
            ),
            (
                &[("resource", &resource), ("audience", "other-service")],
                "invalid_target",
            ),
            (&[("requested_token_type", id_token)], "invalid_request"),
            (&[("scope", "read")], "invalid_scope"),
        ];
        for (extra, error) in refused {
            let mut params = params.to_vec();
            params.retain(|(name, _)| extra.iter().all(|(other, _)| other != name));
            let answer = site.token(&[&params, extra].concat()).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST);
            assert_eq!(answer.body, json!({ "error": error }));
        }
        let extra = [
            ("requested_token_type", ACCESS_TOKEN),
            ("resource", resource.as_str()),
        ];
        let exchanged = site.token(&[&params[..], &extra].concat()).await.body;
        assert_eq!(exchanged["issued_token_type"], ACCESS_TOKEN);
        let last = seen.lock().unwrap().last().cloned().unwrap();
        assert_eq!(last, ("Test client".into(), ACCESS_TOKEN.into()));
        let access = bearer(&exchanged["access_token"]);
        assert_eq!(site.tools(&access).await.status, StatusCode::OK);
        let refreshed = site.refresh(&client_id, &exchanged["refresh_token"]).await;
        assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
    });
}
