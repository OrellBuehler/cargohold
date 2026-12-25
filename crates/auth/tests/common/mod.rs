#![allow(dead_code)]

use std::sync::{Arc, Mutex};

use cargohold::{
    Auth, Body, Cms, CmsParts, Collection, Config, Create, Document, DocumentExt, IdType, LocalApi,
    Memory, Page, Result, TotalDocs, Value,
    db::{Count, Database, DbContext, Find, FindOne, UpdateOne},
    document, handle, json, start, text,
};
use http::{HeaderMap, Request, StatusCode, header::SET_COOKIE};

pub const PASSWORD: &str = "a long password";

pub struct Answer {
    pub status: StatusCode,
    pub cookie: String,
    pub headers: HeaderMap,
    pub body: Value,
}

pub struct Client {
    pub cms: Cms,
    pub headers: Vec<(&'static str, String)>,
}

impl Client {
    pub async fn send(&self, method: &str, path: &str, body: Value) -> Answer {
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
        let headers = response.headers().clone();
        let cookie = response.headers().get(SET_COOKIE);
        let cookie = cookie.map_or("", |cookie| cookie.to_str().unwrap()).into();
        let body = response.into_body().collect(usize::MAX).await.unwrap();
        Answer {
            status,
            cookie,
            headers,
            body: serde_json::from_slice(&body).unwrap(),
        }
    }

    pub async fn post(&self, path: &str, body: Value) -> Answer {
        self.send("POST", path, body).await
    }

    pub async fn login(&self, password: &str) -> Answer {
        let body = json!({ "email": "Dev@Example.com ", "password": password });
        self.post("/api/users/login", body).await
    }

    pub async fn sees_users(&self) -> bool {
        let answer = self.send("GET", "/api/users", json!({})).await;
        answer.status == StatusCode::OK
    }

    pub fn with(&self, name: &'static str, value: String) -> Self {
        Self {
            cms: self.cms.clone(),
            headers: vec![(name, value)],
        }
    }

    pub fn with_token(&self, token: &Value) -> Self {
        self.with("authorization", format!("JWT {}", token.as_str().unwrap()))
    }
}

pub fn users(auth: Auth) -> Collection {
    let mut collection = Collection::new("users")
        .auth(auth.clone())
        .field(text("name"));
    for field in cargohold_auth::fields(&auth, &[]) {
        collection = collection.field(field);
    }
    for endpoint in cargohold_auth::endpoints(&auth) {
        collection = collection.endpoint(endpoint);
    }
    collection
        .hooks
        .before_read
        .extend(cargohold_auth::before_read(&auth));
    collection
}

pub fn run<F: Future<Output = ()>>(collection: Collection, test: impl FnOnce(Client) -> F) {
    run_config(Config::new("secret", Memory).collection(collection), test);
}

pub fn run_config<F: Future<Output = ()>>(mut config: Config, test: impl FnOnce(Client) -> F) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        for collection in &mut config.collections {
            let access = std::mem::take(&mut collection.access);
            collection.access = cargohold_auth::collection_access(&collection.slug, access);
        }
        config.settings.auth.password_hash_iterations = 100_000;
        let cms = start(config).await.unwrap();
        test(Client {
            cms,
            headers: Vec::new(),
        })
        .await;
    });
}

pub async fn stored_user(client: &Client) -> Document {
    let find = FindOne::new("users");
    let context = DbContext::default();
    let user = client.cms.db.find_one(&context, find).await.unwrap();
    user.unwrap()
}

pub async fn change_user(client: &Client, data: Document) {
    let id = stored_user(client).await.id().unwrap();
    let update = UpdateOne::new("users", data).id(id);
    let context = DbContext::default();
    client.cms.db.update_one(&context, update).await.unwrap();
}

pub async fn add_user(client: &Client) -> Document {
    let data = document! { "email": "dev@example.com", "password": PASSWORD };
    let create = Create::new("users", data).override_access(true);
    client.cms.create(create).await.unwrap()
}

pub struct Watched {
    inner: Arc<dyn Database>,
    pub calls: Mutex<Vec<&'static str>>,
    pub new_password: Mutex<Option<Document>>,
}

pub fn watch(cms: &Cms) -> (Cms, Arc<Watched>) {
    let watched = Arc::new(Watched {
        inner: cms.db.clone(),
        calls: Mutex::default(),
        new_password: Mutex::default(),
    });
    let cms = Cms::new(CmsParts {
        config: cms.config.clone(),
        db: watched.clone(),
        email: cms.email.clone(),
        kv: cms.kv.clone(),
        operations: cms.operations.clone(),
    });
    (cms, watched)
}

impl Watched {
    fn note(&self, call: &'static str) {
        self.calls.lock().unwrap().push(call);
    }
}

#[async_trait::async_trait]
impl Database for Watched {
    fn name(&self) -> &str {
        self.inner.name()
    }

    fn default_id_type(&self) -> IdType {
        self.inner.default_id_type()
    }

    async fn count(&self, context: &DbContext, args: Count) -> Result<TotalDocs> {
        self.note("count");
        self.inner.count(context, args).await
    }

    async fn find(&self, context: &DbContext, args: Find) -> Result<Page> {
        self.note("find");
        self.inner.find(context, args).await
    }

    async fn find_one(&self, context: &DbContext, args: FindOne) -> Result<Option<Document>> {
        self.note("find_one");
        self.inner.find_one(context, args).await
    }

    async fn update_one(&self, context: &DbContext, args: UpdateOne) -> Result<Option<Document>> {
        self.note("update_one");
        let new_password = match args.data.contains_key("hash") {
            true => self.new_password.lock().unwrap().take(),
            false => None,
        };
        if let Some(data) = new_password {
            let user = self.inner.find_one(context, FindOne::new("users")).await?;
            let update = UpdateOne::new("users", data).id(user.unwrap().id().unwrap());
            self.inner.update_one(context, update).await?;
        }
        self.inner.update_one(context, args).await
    }
}
