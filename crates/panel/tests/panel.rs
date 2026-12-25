use std::{env, fs};

use cargohold::{
    AccessArgs, AdminConfig, Auth, Body, Cms, Collection, CollectionAdmin, ComponentData,
    ComponentDataArgs, ConditionArgs, Config, Create, DocumentExt, Element, FallbackLocale,
    FieldAccessArgs, FieldAdmin, FindById, Hierarchy, Id, LocalApi, Localization, Memory, Panel,
    PanelFiles, UpdateById, ValidateArgs, Validity, Value, array, document, handle, json, select,
    slug, start, text,
};
use cargohold_panel::AdminPanel;
use http::{HeaderMap, Request, StatusCode, header::SET_COOKIE};

struct Client {
    cms: Cms,
    token: Option<String>,
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Client {
    async fn post(&self, path: &str, body: Value) -> Answer {
        self.send("POST", path, body).await
    }

    async fn send(&self, method: &str, path: &str, body: Value) -> Answer {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header("host", "localhost")
            .header("content-type", "application/json");
        if let Some(token) = &self.token {
            request = request.header("authorization", format!("JWT {token}"));
        }
        let request = request.body(Body::from(body.to_string())).unwrap();
        let response = handle(&self.cms, request).await;
        Answer {
            status: response.status(),
            headers: response.headers().clone(),
            body: serde_json::from_slice(&response.into_body().collect(usize::MAX).await.unwrap())
                .unwrap(),
        }
    }

    async fn page(&self, segments: &[&str]) -> Value {
        let body = json!({ "segments": segments, "searchParams": {} });
        let answer = self.post("/api/panel/page", body).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        answer.body
    }

    async fn call(&self, name: &str, args: Value) -> Answer {
        let body = json!({ "name": name, "args": args });
        self.post("/api/panel/server-function", body).await
    }

    async fn login(mut self) -> Self {
        let user = document! { "email": "dev@example.com", "password": "a long password" };
        let create = Create::new("users", user.clone()).override_access(true);
        self.cms.create(create).await.unwrap();
        let answer = self.post("/api/users/login", json!(user)).await;
        self.token = Some(answer.body["token"].as_str().unwrap().into());
        self
    }
}

fn run<F: Future<Output = ()>>(collections: Vec<Collection>, test: impl FnOnce(Client) -> F) {
    run_with(AdminConfig::default(), collections, test);
}

fn run_with<F: Future<Output = ()>>(
    admin: AdminConfig,
    collections: Vec<Collection>,
    test: impl FnOnce(Client) -> F,
) {
    let mut config = Config::new("a secret of the app", Memory)
        .admin(admin)
        .collection(Collection::new("users").auth(Auth::default()));
    for collection in collections {
        config = config.collection(collection);
    }
    config.settings.localization = Some(Localization::new(["en".into(), "de".into()], "en"));
    config.settings.auth.password_hash_iterations = 100_000;
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let cms = start(config).await.unwrap();
        test(Client { cms, token: None }).await;
    });
}

fn posts() -> Collection {
    let title = text("title")
        .required()
        .validate(|_: ValidateArgs| Validity::Valid)
        .admin(FieldAdmin::new().condition(|_: ConditionArgs| true));
    let secret = text("secret").read_access(|_: FieldAccessArgs| false);
    Collection::new("posts")
        .field(title)
        .field(secret)
        .field(array("rows").field(text("name").localized()))
}

fn collections(page: &Value) -> Vec<&str> {
    let collections = page["clientConfig"]["collections"].as_array().unwrap();
    let slugs = collections.iter().map(|one| one["slug"].as_str().unwrap());
    slugs.collect()
}

#[test]
fn visitors_get_the_login_page() {
    run(vec![posts()], async |client| {
        let page = client.page(&["collections", "posts"]).await;
        let url = "/admin/login?redirect=%2Fadmin%2Fcollections%2Fposts";
        assert_eq!(page, json!({ "type": "redirect", "url": url }));
        let page = client.page(&["login"]).await;
        assert_eq!(page["url"], "/admin/create-first-user");

        let client = Client {
            token: None,
            ..client.login().await
        };
        let page = client.page(&["login"]).await;
        assert_eq!(page["viewType"], "login");
        assert!(collections(&page).iter().all(|slug| *slug == "users"));

        let answer = client.call("get-default-layout", json!({})).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    });
}

#[test]
fn the_browser_only_gets_what_the_user_may_see() {
    let closed = Collection::new("closed")
        .read_access(|_: AccessArgs| false)
        .field(text("title"));
    run(vec![posts(), closed], async |client| {
        let client = client.login().await;
        let page = client.page(&["collections", "posts", "create"]).await;
        let text = page.to_string();
        assert!(collections(&page).contains(&"posts"));
        assert!(!text.contains("$function"), "a function has no place here");
        assert!(!text.contains("a secret of the app"));

        let fields = json!({ "title": { "value": "One", "initialValue": "One" } });
        let args = json!({
            "collectionSlug": "posts",
            "formState": fields,
            "operation": "create",
            "schemaPath": "posts",
        });
        let answer = client.call("form-state", args).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert_eq!(answer.body["state"]["title"]["value"], "One");
    });
}

#[test]
fn a_language_is_kept_in_a_cookie() {
    run(Vec::new(), async |client| {
        let client = client.login().await;
        let answer = client
            .call("switch-language", json!({ "lang": "de" }))
            .await;
        let cookie = answer.headers[SET_COOKIE].to_str().unwrap();
        assert!(cookie.starts_with("payload-lng=de; Path=/; Max-Age="));

        let args = json!({ "lang": "de; Domain=example.com" });
        let answer = client.call("switch-language", args).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
        assert!(!answer.headers.contains_key(SET_COOKIE));
    });
}

#[test]
fn suggested_slugs_are_free() {
    let posts = posts().field(slug("slug").use_as_slug("title"));
    run(vec![posts], async |client| {
        let client = client.login().await;
        let data = document! { "title": "One", "slug": "one" };
        let create = Create::new("posts", data).override_access(true);
        let id = client.cms.create(create).await.unwrap().id().unwrap();
        let suggest = async |value: Value, id: Value| {
            let args = json!({
                "collectionSlug": "posts",
                "data": {},
                "id": id,
                "path": "slug",
                "valueToSlugify": value,
            });
            client.call("slugify", args).await.body
        };
        assert_eq!(suggest("One".into(), Value::Null).await, "one-1");
        assert_eq!(suggest("One".into(), id.into()).await, "one");
        assert_eq!(suggest("New post!".into(), Value::Null).await, "new-post");
        assert_eq!(suggest(Value::Null, Value::Null).await, "post-1");
    });
}

#[test]
fn a_locale_fills_the_gaps_of_another() {
    let posts = Collection::new("posts")
        .field(text("title").localized())
        .field(text("subtitle").localized())
        .field(array("rows").field(text("name").localized()));
    run(vec![posts], async |client| {
        let client = client.login().await;
        let data = document! {
            "title": "English", "subtitle": "Second", "rows": [{ "name": "Row" }],
        };
        let create = Create::new("posts", data).override_access(true);
        let id = client.cms.create(create).await.unwrap().id().unwrap();
        let german = document! { "title": "Deutsch" };
        let update = UpdateById::new("posts", id.clone(), german)
            .locale("de")
            .override_access(true);
        client.cms.update_by_id(update).await.unwrap();

        let args = json!({
            "collectionSlug": "posts", "docID": id, "fromLocale": "en", "toLocale": "de",
        });
        let answer = client.call("copy-data-from-locale", args).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        let find = FindById::new("posts", id)
            .locale("de")
            .fallback_locale(FallbackLocale::Disabled)
            .override_access(true);
        let post = client.cms.find_by_id(find).await.unwrap().unwrap();
        assert_eq!(post["title"], "Deutsch");
        assert_eq!(post["subtitle"], "Second");
        assert_eq!(post["rows"][0]["name"], "Row");
    });
}

#[test]
fn only_targets_with_schedules_can_be_scheduled() {
    run(vec![posts()], async |client| {
        let client = client.login().await;
        for args in [
            json!({ "collectionSlug": "posts", "id": 1 }),
            json!({ "collectionSlug": "nothing", "id": 1 }),
            json!({}),
        ] {
            let answer = client.call("get-upcoming-scheduled-publish", args).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN);
        }
        let args = json!({ "doc": { "relationTo": "posts", "value": 1 }, "type": "publish" });
        let answer = client.call("schedule-publish", args).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN);
    });
}

#[test]
fn files_keep_their_folder_and_type() {
    let dir = env::temp_dir().join(format!("cargohold-panel-{}", std::process::id()));
    fs::create_dir_all(dir.join("fonts")).unwrap();
    fs::write(dir.join("a.js.br"), "compressed").unwrap();
    fs::write(dir.join("fonts/a.woff2"), "font").unwrap();
    let panel = AdminPanel::new(PanelFiles::from_dir(&dir).unwrap());
    fs::remove_dir_all(&dir).unwrap();
    let script = panel.file("a.js.br").unwrap();
    assert_eq!(script.mimetype, "text/javascript; charset=utf-8");
    let font = panel.file("fonts/a.woff2").unwrap();
    assert_eq!(font.mimetype, "font/woff2");
    assert_eq!(&font.data[..], b"font");
    assert!(panel.file("../a.js").is_none());
}

#[test]
fn preferences_belong_to_a_user() {
    run(Vec::new(), async |client| {
        let path = "/api/payload-preferences/pinned-documents";
        let value = json!({ "value": { "items": [] } });
        let answer = client.post(path, value.clone()).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);

        let client = client.login().await;
        let answer = client.post(path, value).await;
        assert_eq!(answer.status, StatusCode::OK);
        assert_eq!(answer.body["doc"]["value"], json!({ "items": [] }));
    });
}

#[test]
fn pinned_documents_ignore_a_sort_the_user_may_not_use() {
    let secret = text("secret").read_access(|_: FieldAccessArgs| false);
    let posts = Collection::new("posts")
        .default_sort("secret")
        .field(text("title"))
        .field(secret);
    run(vec![posts], async |client| {
        let client = client.login().await;
        let mut items = Vec::new();
        for title in ["One", "Two"] {
            let create = Create::new("posts", document! { "title": title }).override_access(true);
            let id = client.cms.create(create).await.unwrap().id().unwrap();
            items.insert(0, json!({ "collectionSlug": "posts", "id": id }));
        }
        let path = "/api/payload-preferences/pinned-documents";
        let value = json!({ "value": { "items": items } });
        client.post(path, value).await;

        let args = json!({ "limit": 4, "page": 1, "type": "pinned" });
        let answer = client.call("get-activity-widget-docs", args).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        let shown = answer.body["items"].as_array().unwrap().iter();
        let shown: Vec<_> = shown.map(|item| &item["id"]).collect();
        let pinned: Vec<_> = items.iter().map(|item| &item["id"]).collect();
        assert_eq!(shown, pinned);
    });
}

#[test]
fn the_sidebar_opens_the_tree_at_the_selected_document() {
    let pages = Collection::new("pages")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .hierarchy(Hierarchy::new().parent_field_name("parent"));
    run(vec![pages], async |client| {
        let client = client.login().await;
        let mut ids: Vec<Id> = Vec::new();
        for title in ["Shoes", "Boots", "Rubber boots"] {
            let data = document! { "title": title, "parent": ids.last() };
            let create = Create::new("pages", data).override_access(true);
            ids.push(client.cms.create(create).await.unwrap().id().unwrap());
        }
        let args = json!({
            "tabSlug": "hierarchy-pages",
            "searchParams": { "parent": ids[1].to_string() },
        });
        let tab = client.call("render-tab", args).await.body;
        let props = &tab["component"]["props"];
        assert_eq!(props["hierarchyCollectionSlug"], "pages");
        assert_eq!(props["parentFieldName"], "parent");
        assert_eq!(props["initialExpandedNodes"], json!([ids[0], ids[1]]));
        let docs = props["initialData"]["docs"].as_array().unwrap().iter();
        let titles: Vec<_> = docs.map(|doc| &doc["title"]).collect();
        assert_eq!(titles, ["Shoes", "Boots", "Rubber boots"]);
    });
}

#[test]
fn drawers_and_tables_answer_partial_requests() {
    run(vec![posts()], async |client| {
        let client = client.login().await;
        let args = json!({ "collectionSlug": "posts", "redirectAfterDelete": false });
        let drawer = client.call("render-document", args).await.body.to_string();
        assert!(
            drawer.contains(r#""redirectAfterDelete":false"#),
            "{drawer}"
        );
        assert!(!drawer.contains("redirectAfterDuplicate"));

        let args = json!({
            "collectionSlug": "posts",
            "data": { "docs": [{ "id": 1, "title": "One" }] },
        });
        let table = client.call("table-state", args).await;
        assert_eq!(table.status, StatusCode::OK, "{}", table.body);
        assert_eq!(table.body["data"]["docs"][0]["title"], "One");
    });
}

#[test]
fn an_option_can_have_a_drawing_as_label() {
    let drawing = Element::new("svg").prop("id", "ship");
    let posts = posts().field(select("kind", [("ship", drawing)]));
    run(vec![posts], async |client| {
        let page = client.login().await.page(&["collections", "posts"]).await;
        let collections = page["clientConfig"]["collections"].as_array().unwrap();
        let posts = collections.iter().find(|item| item["slug"] == "posts");
        let fields = posts.unwrap()["fields"].as_array().unwrap();
        let kind = fields.iter().find(|field| field["name"] == "kind").unwrap();
        let label = &kind["options"][0]["label"];
        assert_eq!(label["$component"], "svg");
        assert_eq!(label["props"]["id"], "ship");
    });
}

#[test]
fn components_get_data_from_the_server() {
    let banner = "/Banner#Banner";
    let admin = AdminConfig::new()
        .add_component("beforeNav", banner)
        .add_component("providers", banner)
        .load_component_data(banner, |args: ComponentDataArgs| {
            match args.collection_slug.as_deref() {
                Some("hidden") => ComponentData::Redirect("/admin".into()),
                slug => ComponentData::Props(document! { "slug": slug }),
            }
        });
    let hidden = Collection::new("hidden").field(text("title"));
    run_with(admin, vec![posts(), hidden], async |client| {
        let client = client.login().await;
        let page = client.page(&["collections", "posts"]).await;
        let nav = &page["templateProps"]["nav"]["props"]["beforeNav"][0];
        assert_eq!(nav["$component"], banner);
        assert_eq!(nav["props"]["slug"], "posts");
        let page = client.page(&["collections", "hidden"]).await;
        assert_eq!(page, json!({ "type": "redirect", "url": "/admin" }));

        let layout = client.send("GET", "/api/panel/layout", json!({})).await;
        let providers = &layout.body["providers"];
        assert_eq!(providers["$component"], banner);
        assert_eq!(providers["props"]["slug"], Value::Null);
        assert!(providers["props"]["children"].is_object());
    });
}
