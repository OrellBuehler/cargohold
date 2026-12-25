use cargohold::{
    AccessArgs, Auth, Authenticate, BeforeChangeArgs, Cms, Collection, Config, Create, Document,
    Error, Find, FindGlobal, LocalApi, Login, Memory, Req, RequestOptions, Sort, User, document,
    field, start, text,
};

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

fn posts() -> Collection {
    Collection::new("posts")
        .versions(false)
        .read_access(|_| true)
        .field(text("title"))
}

async fn cms(collections: impl IntoIterator<Item = Collection>) -> Cms {
    let config = Config::new("secret", Memory);
    let config = collections.into_iter().fold(config, Config::collection);
    start(config).await.unwrap()
}

async fn create(cms: &Cms, title: &str) {
    let args = Create::new("posts", document! { "title": title });
    cms.create(args.override_access(true)).await.unwrap();
}

#[test]
fn one_document_is_found() {
    run(async {
        let cms = cms([posts()]).await;
        for title in ["a", "b", "b"] {
            create(&cms, title).await;
        }
        let titled = |title: &str| Find::new("posts").filter(field("title").equals(title));
        let title = |doc: Option<Document>| doc.map(|doc| doc["title"].clone());

        let first = Find::new("posts").sort(Sort::from("-title"));
        assert_eq!(title(cms.find_one(first).await.unwrap()), Some("b".into()));
        assert_eq!(cms.find_one(titled("c")).await.unwrap(), None);

        assert_eq!(
            title(cms.find_unique(titled("a")).await.unwrap()),
            Some("a".into())
        );
        assert_eq!(cms.find_unique(titled("c")).await.unwrap(), None);
        let error = cms.find_unique(titled("b")).await.unwrap_err();
        assert_eq!(
            error.message,
            "Expected at most one document in the \"posts\" collection to match the query, but found more than one."
        );
        let quiet = titled("b").disable_errors(true);
        assert_eq!(cms.find_unique(quiet).await.unwrap(), None);
    });
}

#[test]
fn unknown_slugs_are_named() {
    run(async {
        let cms = cms([posts()]).await;
        let error = cms.find(Find::new("nothing")).await.unwrap_err();
        assert_eq!(
            error.message,
            "The collection with slug nothing can't be found. Find Operation."
        );
        let error = cms
            .login(Login::new("nothing", Document::new()))
            .await
            .unwrap_err();
        assert_eq!(
            error.message,
            "The collection with slug nothing can't be found. Login Operation."
        );
        let error = cms
            .find_global(FindGlobal::new("nothing"))
            .await
            .unwrap_err();
        assert_eq!(
            error.message,
            "The global with slug nothing can't be found."
        );
    });
}

#[test]
fn tokens_are_hidden_when_the_collection_says_so() {
    run(async {
        for hides_token in [false, true] {
            let auth = Auth::new().remove_token_from_responses(hides_token);
            let users = Collection::new("users").versions(false).auth(auth);
            let cms = cms([users]).await;
            let account = document! { "email": "me@example.com", "password": "secret" };
            let args = Create::new("users", account.clone()).override_access(true);
            cms.create(args).await.unwrap();
            let result = cms.login(Login::new("users", account)).await.unwrap();
            assert!(result.user.is_some());
            assert_eq!(result.token.is_none(), hides_token);
        }
    });
}

#[test]
fn nested_calls_share_the_context_but_not_the_user() {
    run(async {
        let log = Collection::new("log")
            .versions(false)
            .create_access(|args: AccessArgs| args.user().is_some())
            .field(text("entry"))
            .before_change(|args: BeforeChangeArgs| {
                let from = args.req.context.get("from").unwrap();
                let depth = args.req.context.get("depth").unwrap();
                let answer = format!("{} {depth}", from.as_str().unwrap());
                args.req.context.set("answer", answer);
                let mut data = args.data;
                data.insert("entry".into(), from);
                data
            });
        let posts = posts().before_change(|args: BeforeChangeArgs| async move {
            args.req.context.set("from", "posts");
            let entry = Create::new("log", Document::new())
                .req(&args.req)
                .user(User::new("users", document! { "id": 1 }))
                .context(document! { "depth": 2 });
            args.req.cms.create(entry).await?;
            assert!(args.req.user.is_none());
            assert_eq!(args.req.context.get("depth"), Some(2.into()));
            let mut data = args.data;
            data.insert("title".into(), args.req.context.get("answer").unwrap());
            Ok::<_, Error>(data)
        });
        let cms = cms([log, posts]).await;
        let req: Req = cms.request(RequestOptions::default());
        let args = Create::new("posts", Document::new()).req(&req);
        let post = cms.create(args.override_access(true)).await.unwrap();
        assert_eq!(post["title"], "posts 2");
        assert_eq!(req.context.get("from"), Some("posts".into()));

        let other = cms.request(RequestOptions::default());
        assert_eq!(other.context.get("from"), None);
    });
}

#[test]
fn a_request_is_authenticated_by_its_headers() {
    run(async {
        let users = Collection::new("users").versions(false).auth(true);
        let cms = cms([users, posts()]).await;
        let account = document! { "email": "me@example.com", "password": "secret" };
        let args = Create::new("users", account.clone()).override_access(true);
        cms.create(args).await.unwrap();
        let token = cms.login(Login::new("users", account)).await.unwrap().token;
        let mut headers = http::HeaderMap::new();
        let token = format!("JWT {}", token.unwrap());
        headers.insert("authorization", token.parse().unwrap());
        let args = Authenticate {
            headers: headers.into(),
            ..Authenticate::default()
        };
        let known = cms.auth(None, args).await.unwrap();
        assert_eq!(known.user.unwrap().collection(), "users");
        assert!(known.permissions.can_access_admin);
        let unknown = cms.auth(None, Authenticate::default()).await.unwrap();
        assert!(unknown.user.is_none());
        assert!(!unknown.permissions.can_access_admin);
    });
}
