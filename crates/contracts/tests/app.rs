use std::{
    pin::pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};

use cargohold_contracts::{
    Access, AccessArgs, AdminConfig, BaseAccess, BeforeChangeArgs, Block, Cms, CmsParts,
    Collection, CollectionAccess, Config, Database, DatabaseAdapter, DisabledIn, Document,
    DocumentExt, Endpoint, Error, Field, FieldAdmin, Find, Global, GraphqlField, IdType, KvAdapter,
    LocaleConfig, Localization, Memory, Operation, Operations, Outcome, Req, RequestOptions,
    Response, Result, SanitizedCollection, SanitizedConfig, SanitizedGlobal, TransactionId, User,
    ValidateArgs, Validity, WITHOUT_HEADERS, array, blocks, db, document, field, group, json,
    json_response, relationship, select, tabs, text, unlabeled_collapsible, unnamed_tab,
};
use http::StatusCode;

fn run<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("not ready"),
    }
}

fn posts() -> Collection {
    Collection::new("posts")
        .drafts(true)
        .read_access(logged_in_or_published)
        .create_access(|_| true)
        .field(text("title").required())
        .field(relationship("author", "users"))
        .field(select("category", ["news", "blog"]).has_many(true))
        .field(array("links").field(text("url").validate(is_url)))
        .field(
            blocks("content")
                .block("shared")
                .block(Block::new("quote").field(text("quote"))),
        )
        .field(
            tabs()
                .tab(unnamed_tab("Meta").field(text("description")))
                .tab(unnamed_tab("More").field(group("seo").field(text("keywords")))),
        )
        .before_change(set_published_at)
        .before_change(async |mut args: BeforeChangeArgs| {
            args.data.insert("checked".into(), true.into());
            Some(args.data)
        })
        .endpoint(Endpoint::get("/count", count))
}

fn logged_in_or_published(args: AccessArgs) -> Access {
    match args.user() {
        Some(_) => Access::Allow,
        None => Access::Where(field("_status").equals("published")),
    }
}

fn is_url(args: ValidateArgs) -> Validity {
    match args.value.as_ref().and_then(|value| value.as_str()) {
        Some(url) if url.starts_with("https://") => Validity::Valid,
        _ => "Not a URL".into(),
    }
}

async fn set_published_at(mut args: BeforeChangeArgs) -> Result<Document> {
    if args.data.text("_status") == Some("published") {
        let doc = args
            .req
            .cms
            .db
            .create(
                &db::DbContext::default(),
                db::Create::new("log", document! { "from": args.data.text("title") }),
            )
            .await?;
        args.data.insert("logged".into(), doc["id"].clone());
    }
    Ok(args.data)
}

async fn count(req: Req) -> Result<Response> {
    let page = req
        .cms
        .operations
        .read
        .find(req.clone(), Find::new("posts"))
        .await?;
    json_response(StatusCode::OK, &json!({ "count": page.info.total_docs }))
}

fn cms() -> Cms {
    let config = Config::new("secret", Memory)
        .admin(AdminConfig::new().user("users"))
        .base_access(
            BaseAccess::new().collections(
                CollectionAccess::default()
                    .admin(|_| true)
                    .delete(|_| false),
            ),
        )
        .localization(Localization::new(
            ["en".into(), LocaleConfig::new("de", "Deutsch")],
            "en",
        ))
        .collection(posts())
        .collection(Collection::new("users").auth(true))
        .global(Global::new("menu").field(text("title")));
    run(async {
        let config = Arc::new(SanitizedConfig {
            collections: config
                .collections
                .into_iter()
                .map(SanitizedCollection::from)
                .map(Arc::new)
                .collect(),
            globals: config
                .globals
                .into_iter()
                .map(SanitizedGlobal::from)
                .map(Arc::new)
                .collect(),
            blocks: Vec::new(),
            settings: config.settings,
        });
        let db = DatabaseAdapter::connect(&Memory, config.clone()).await?;
        let kv = KvAdapter::connect(&Memory, db.clone()).await?;
        Ok::<_, Error>(Cms::new(CmsParts {
            config,
            db,
            email: None,
            kv,
            operations: Operations::default(),
        }))
    })
    .unwrap()
}

#[test]
fn an_app_can_be_defined_and_called() {
    let cms = cms();
    let posts = cms.collection("posts").unwrap();
    let req = cms.request(RequestOptions::default());

    let access = |req: &Req| {
        let args = AccessArgs::new(req, "posts");
        run(posts.access.read.as_ref().unwrap().call(args)).unwrap()
    };
    assert_eq!(
        access(&req),
        Access::Where(field("_status").equals("published"))
    );
    let user = User::new("users", document! { "id": 1 });
    assert_eq!(
        access(&req.with(|parts| parts.user = Some(user))),
        Access::Allow
    );

    let mut data = document! { "title": "Hello", "_status": "published" };
    for hook in &posts.hooks.before_change {
        data = run(hook.call(BeforeChangeArgs {
            data: data.clone(),
            draft: false,
            collection: posts.clone(),
            operation: Operation::Create,
            original_doc: None,
            override_access: false,
            override_lock: true,
            req: req.clone(),
        }))
        .unwrap()
        .unwrap();
    }
    assert_eq!(data["logged"], 1);
    assert_eq!(data["checked"], true);

    let error = run(count(req)).unwrap_err();
    assert_eq!(error.status, StatusCode::NOT_IMPLEMENTED);
}

#[test]
fn a_config_is_written_as_data() {
    let cms = cms();
    let config = json!(cms.config);
    assert!(config.get("secret").is_none());
    assert_eq!(config["routes"]["graphQLPlayground"], "/graphql-playground");
    assert_eq!(config["localization"]["locales"][1]["code"], "de");
    assert_eq!(
        config["baseAccess"],
        json!({ "collections": { "admin": { "$function": true }, "delete": { "$function": true } } })
    );

    let posts = &config["collections"][0];
    assert_eq!(posts["access"]["read"], json!({ "$function": true }));
    assert_eq!(posts["versions"]["maxPerDoc"], 100);
    assert_eq!(posts["fields"][0]["type"], "text");
    assert_eq!(posts["fields"][0]["required"], true);
    assert_eq!(posts["fields"][1]["relationTo"], "users");
    assert_eq!(posts["fields"][2]["options"], json!(["news", "blog"]));
    let names: Vec<_> = posts["flattenedFields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "title",
            "author",
            "category",
            "links",
            "content",
            "description",
            "seo"
        ]
    );
}

#[test]
fn off_is_written_as_false() {
    let admin = |admin: AdminConfig| json!(admin).get("autoLogin").cloned();
    assert_eq!(admin(AdminConfig::new()), None);
    assert_eq!(
        admin(AdminConfig::new().auto_login(false)),
        Some(json!(false))
    );
    let field = Field::from(
        unlabeled_collapsible()
            .admin(FieldAdmin::new().disabled(DisabledIn {
                group_by: Some(true),
                ..DisabledIn::default()
            }))
            .graphql(GraphqlField {
                complexity: Some(2),
            })
            .json_schema_override(|args| args.json_schema),
    );
    assert_eq!(
        json!(field),
        json!({
            "type": "collapsible",
            "admin": { "disabled": { "groupBy": true } },
            "graphQL": { "complexity": 2 },
            "jsonSchema": [{ "$function": true }],
        })
    );
}

#[test]
fn marks_stay_with_a_request() {
    let cms = cms();
    let req = cms.request(RequestOptions::default());
    let inner = cms.request(RequestOptions {
        req: Some(req.clone()),
        ..RequestOptions::default()
    });
    inner.with(|parts| parts.locale = None).marks.set("a", 1);
    assert_eq!(req.marks.get("a"), Some(json!(1)));
    assert_eq!(req.context.get("a"), None);
    let other = cms.request(RequestOptions::default());
    assert_eq!(other.marks.get("a"), None);
}

#[test]
fn an_operation_gives_headers_to_a_request_without() {
    let cms = cms();
    let req = cms.request(RequestOptions::default());
    req.marks.set(WITHOUT_HEADERS, true);
    cms.request(RequestOptions {
        req: Some(req.clone()),
        ..RequestOptions::default()
    });
    assert_eq!(req.marks.get(WITHOUT_HEADERS), None);
}

#[test]
fn requests_choose_locales_like_payload() {
    let cms = cms();
    let request = |options: RequestOptions| {
        let req = cms.request(options);
        (json!(req.locale), json!(req.fallback_locale))
    };
    let options = RequestOptions::default;
    assert_eq!(request(options()), (json!("en"), json!("en")));
    assert_eq!(
        request(RequestOptions {
            locale: Some("*".into()),
            fallback_locale: Some("none".into()),
            ..options()
        }),
        (json!("all"), json!(false))
    );

    let outer = cms.request(RequestOptions {
        locale: Some("de".into()),
        user: Some(Some(document! { "id": 1 }.into())),
        ..options()
    });
    assert_eq!(outer.user.as_ref().unwrap().collection(), "users");
    let inner = cms.request(RequestOptions {
        req: Some(outer.clone()),
        context: Some(document! { "seen": true }),
        ..options()
    });
    assert_eq!(json!(inner.locale), "de");
    assert_eq!(outer.context.get("seen"), Some(json!(true)));
}

#[derive(Default)]
struct Transactions(Mutex<Vec<&'static str>>);

impl Transactions {
    fn add(&self, step: &'static str) {
        self.0.lock().unwrap().push(step);
    }
}

#[async_trait::async_trait]
impl Database for Transactions {
    fn name(&self) -> &str {
        "transactions"
    }

    fn default_id_type(&self) -> IdType {
        IdType::Number
    }

    async fn begin_transaction(&self) -> Result<Option<TransactionId>> {
        self.add("begin");
        Ok(Some("1".into()))
    }

    async fn commit_transaction(&self, _: &TransactionId) -> Result<()> {
        self.add("commit");
        Ok(())
    }

    async fn rollback_transaction(&self, _: &TransactionId) -> Result<()> {
        self.add("rollback");
        Ok(())
    }

    fn abandon_transaction(&self, _: &TransactionId) {
        self.add("abandon");
    }
}

#[test]
fn every_transaction_comes_to_an_end() {
    let known = cms();
    let db = Arc::new(Transactions::default());
    let cms = Cms::new(CmsParts {
        config: known.config.clone(),
        db: db.clone(),
        email: None,
        kv: known.kv.clone(),
        operations: Operations::default(),
    });
    let req = cms.request(RequestOptions::default());
    let steps = || std::mem::take(&mut *db.0.lock().unwrap());

    let nested = |req: Req| async move { req.transaction(|_| async { Ok(1) }).await };
    assert_eq!(run(req.transaction(nested)).unwrap(), 1);
    assert_eq!(steps(), ["begin", "commit"]);

    let stopped = req.transaction(|_| async { Err::<(), _>(Error::internal("stop")) });
    assert_eq!(run(stopped).unwrap_err().message, "stop");
    assert_eq!(steps(), ["begin", "rollback"]);

    let mut waiting = Box::pin(req.transaction(|_| std::future::pending::<Result<()>>()));
    let mut context = Context::from_waker(Waker::noop());
    assert!(waiting.as_mut().poll(&mut context).is_pending());
    assert_eq!(steps(), ["begin"]);
    drop(waiting);
    assert_eq!(steps(), ["abandon"]);
}

#[test]
fn work_can_wait_for_the_end_of_a_transaction() {
    let request = |db: Arc<dyn Database>| {
        let known = cms();
        let cms = Cms::new(CmsParts {
            config: known.config.clone(),
            db,
            email: None,
            kv: known.kv.clone(),
            operations: Operations::default(),
        });
        cms.request(RequestOptions::default())
    };
    let outcomes = Arc::new(Mutex::new(Vec::new()));
    let seen = || std::mem::take(&mut *outcomes.lock().unwrap());
    let add = |req: &Req| {
        let outcomes = outcomes.clone();
        req.after_transaction(move |outcome| async move {
            outcomes.lock().unwrap().push(outcome);
        });
    };
    let failed = || Err::<(), _>(Error::internal("stop"));

    let req = request(Arc::new(Transactions::default()));
    let work = async |req: Req| {
        req.transaction(async |req| {
            add(&req);
            Ok(())
        })
        .await?;
        assert_eq!(seen(), []);
        Ok(())
    };
    run(req.transaction(work)).unwrap();
    assert_eq!(seen(), [Outcome::Saved]);

    let work = async |req: Req| {
        add(&req);
        failed()
    };
    run(req.transaction(work)).unwrap_err();
    assert_eq!(seen(), [Outcome::RolledBack]);
    run(req.without_transaction(work)).unwrap_err();
    assert_eq!(seen(), [Outcome::Unknown]);

    let id: TransactionId = "own".into();
    let own = req.with(|parts| parts.transaction = Some(id.clone()));
    run(own.transaction(work)).unwrap_err();
    run(own.without_transaction(work)).unwrap_err();
    assert_eq!(seen(), []);
    run(req.cms.commit_transaction(&id)).unwrap();
    assert_eq!(seen(), [Outcome::Saved, Outcome::Saved]);

    let req = request(cms().db.clone());
    run(req.transaction(work)).unwrap_err();
    assert_eq!(seen(), [Outcome::Unknown]);
}

#[test]
fn a_transaction_that_ended_early_is_an_error() {
    let db = Arc::new(Transactions::default());
    let known = cms();
    let cms = Cms::new(CmsParts {
        config: known.config.clone(),
        db: db.clone(),
        email: None,
        kv: known.kv.clone(),
        operations: Operations::default(),
    });
    let req = cms.request(RequestOptions::default());
    let steps = || std::mem::take(&mut *db.0.lock().unwrap());

    let work = async |req: Req| {
        let id = req.transaction.clone().unwrap();
        assert!(id.is_open() && !id.is_lost());
        req.cms.rollback_transaction(&id).await?;
        assert!(!id.is_open());
        assert!(id.is_lost());
        Ok(id)
    };
    let error = run(req.transaction(work)).unwrap_err();
    assert_eq!(error.message, Error::lost_transaction().message);
    assert_eq!(steps(), ["begin", "rollback"]);

    let work = async |req: Req| {
        let id = req.transaction.clone().unwrap();
        req.cms.commit_transaction(&id).await?;
        assert!(!id.is_open() && !id.is_lost());
        Ok(id)
    };
    let id = run(req.transaction(work)).unwrap();
    run(cms.commit_transaction(&id)).unwrap();
    assert_eq!(steps(), ["begin", "commit"]);

    let own: TransactionId = "own".into();
    run(cms.rollback_transaction(&own)).unwrap();
    assert!(!own.is_lost());
    run(cms.commit_transaction(&own)).unwrap_err();
    assert_eq!(steps(), ["rollback"]);
}
