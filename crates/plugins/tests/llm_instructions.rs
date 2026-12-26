use cargohold::{
    Access, AccessArgs, Auth, Body, Cms, Collection, Config, Create, Document, DocumentExt, Error,
    Find, FindById, Global, Label, Labels, LocalApi, Memory, UpdateById, User, Value, document,
    field, handle, json, languages, start, text,
};
use cargohold_app::DataCall;
use http::{Request, StatusCode};

const SLUG: &str = "payload-llm-instructions";
const CONFIGURED: &str = "Use clear headings.";

#[derive(Clone, Copy, PartialEq)]
enum Rule {
    Allow,
    Deny,
    Fail,
    Some,
}

fn access(rule: Rule) -> impl Fn(AccessArgs) -> cargohold::Result<Access> + Clone {
    move |args: AccessArgs| {
        assert!(args.id.is_none() && args.data.is_none());
        Ok(match rule {
            Rule::Allow => Access::Allow,
            Rule::Deny => Access::Deny,
            Rule::Fail => return Err(Error::api("Unavailable", StatusCode::BAD_GATEWAY)),
            Rule::Some => field("title").equals("Accessible").into(),
        })
    }
}

async fn site(read: Rule, update: Rule) -> (Cms, User) {
    let (read, update) = (access(read), access(update));
    let pages = Collection::new("pages")
        .field(text("title"))
        .labels(Labels::new(
            Label::languages([("de", "Seite"), ("en", "Page")]),
            Label::languages([("de", "Seiten"), ("en", "Pages")]),
        ))
        .llm_instructions(CONFIGURED)
        .read_access(read.clone())
        .update_access(update.clone());
    let settings = Global::new("settings")
        .field(text("title"))
        .label(Label::languages([
            ("de", "Einstellungen"),
            ("en", "Settings"),
        ]))
        .read_access(read)
        .update_access(update);
    let users = Collection::new("users").auth(Auth::default());
    let mut config = Config::new("secret", Memory)
        .collections([users, pages])
        .global(settings);
    config.settings.auth.password_hash_iterations = 100_000;
    config.settings.i18n.supported_languages = [languages::de(), languages::en()].into();
    let cms = start(config).await.unwrap();
    let data = document! { "email": "dev@example.com", "password": "a long password" };
    let create = Create::new("users", data).override_access(true);
    let user = User::new("users", cms.create(create).await.unwrap());
    (cms, user)
}

async fn ids(cms: &Cms, user: &User) -> Vec<String> {
    let find = Find::new(SLUG).pagination(false).user(user.clone());
    let docs = cms.find(find).await.unwrap().docs;
    let ids = docs.iter().map(|doc| doc.text("id").unwrap().to_owned());
    let mut ids: Vec<_> = ids.collect();
    ids.sort();
    ids
}

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

#[test]
fn instructions_need_access_to_their_target() {
    run(async {
        for (read, update, can_read, can_edit) in [
            (Rule::Allow, Rule::Allow, true, true),
            (Rule::Some, Rule::Some, true, true),
            (Rule::Allow, Rule::Deny, true, false),
            (Rule::Deny, Rule::Allow, false, false),
        ] {
            let (cms, user) = site(read, update).await;
            let expected = match can_read {
                true => vec!["collection-pages", "collection-users", "global-settings"],
                false => vec!["collection-users"],
            };
            assert_eq!(ids(&cms, &user).await, expected);
            for id in ["collection-pages", "global-settings"] {
                let find = FindById::new(SLUG, id).user(user.clone());
                assert_eq!(cms.find_by_id(find).await.is_ok(), can_read);
                let data = document! { "additionalInstructions": null };
                let update = UpdateById::new(SLUG, id, data).user(user.clone());
                assert_eq!(cms.update_by_id(update).await.is_ok(), can_edit);
            }
        }
    });
}

#[test]
fn configured_instructions_stay_when_saved_ones_cannot_be_read() {
    run(async {
        let (cms, user) = site(Rule::Fail, Rule::Allow).await;
        let req = cms.request(Default::default());
        let req = req.with(|parts| parts.user = Some(user));
        let call = DataCall::new(req, "getCollectionSchema", "pages", Document::new());
        assert_eq!(call.instructions(false).await, CONFIGURED);
    });
}

#[test]
fn titles_follow_the_language_and_searches_the_slug() {
    run(async {
        let (cms, _) = site(Rule::Allow, Rule::Allow).await;
        let send = async |method: &str, path: &str, headers: &[(&str, &str)], body: Value| {
            let mut request = Request::builder()
                .method(method)
                .uri(format!("http://localhost:3000/api{path}"))
                .header("host", "localhost:3000")
                .header("content-type", "application/json");
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let body = Body::from(body.to_string());
            let response = handle(&cms, request.body(body).unwrap()).await;
            let body = response.into_body().collect(usize::MAX).await.unwrap();
            serde_json::from_slice::<Value>(&body).unwrap()
        };
        let login = json!({ "email": "dev@example.com", "password": "a long password" });
        let login = send("POST", "/users/login", &[], login).await;
        let token = format!("JWT {}", login["token"].as_str().unwrap());
        for (language, slug, title) in [
            ("en", "pages", "Pages"),
            ("de", "pages", "Seiten"),
            ("en", "settings", "Settings"),
            ("de", "settings", "Einstellungen"),
        ] {
            let path = format!("/{SLUG}?where[entitySlug][like]={slug}");
            let headers = [("accept-language", language), ("authorization", &token)];
            let found = send("GET", &path, &headers, Value::Null).await;
            assert_eq!(found["totalDocs"], 1, "{found}");
            assert_eq!(found["docs"][0]["title"], title);
        }
        let find = cargohold::db::FindOne::new(SLUG);
        let stored = cms.db.find_one(&Default::default(), find).await.unwrap();
        assert!(!stored.unwrap().contains_key("title"));
    });
}

#[test]
fn adding_missing_instructions_leaves_the_request_alone() {
    run(async {
        let (cms, user) = site(Rule::Allow, Rule::Allow).await;
        let req = cms.request(Default::default());
        let req = req.with(|parts| parts.user = Some(user));
        req.context.set("caller", "first");
        let found = cms
            .find(Find::new(SLUG).override_access(false).req(&req))
            .await;
        assert_eq!(found.unwrap().docs.len(), 3);
        assert_eq!(req.context.to_document(), document! { "caller": "first" });
    });
}
