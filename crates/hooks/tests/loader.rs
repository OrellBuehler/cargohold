use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
    time::Duration,
};

use cargohold::{
    AccessArgs, BeforeOperationArgs, BoxFuture, Cms, Collection, Config, Context, Create, Document,
    Error, Find, Global, Load, LocalApi, Localization, Memory, ReadHookArgs, Req, RequestOptions,
    Result, UpdateGlobal, User, Value, document, group, json, number, relationship, start, text,
};
use cargohold_hooks::join_all;

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

fn collection(slug: &str) -> Collection {
    Collection::new(slug)
        .authorship(false)
        .versions(false)
        .timestamps(false)
        .read_access(|_| true)
}

async fn cms(collections: impl IntoIterator<Item = Collection>) -> Cms {
    let config = collections
        .into_iter()
        .fold(Config::new("secret", Memory), Config::collection);
    start(config).await.unwrap()
}

async fn create(cms: &Cms, slug: &str, data: Document) -> Value {
    let args = Create::new(slug, data).override_access(true).depth(0);
    cms.create(args).await.unwrap()["id"].clone()
}

async fn load_all(req: &Req, loads: impl IntoIterator<Item = Load>) -> Vec<Option<Document>> {
    let loads = loads.into_iter().map(|load| -> BoxFuture<'_, _> {
        Box::pin(async { req.data_loader.load(req, load).await })
    });
    join_all(loads).await.unwrap()
}

#[test]
fn documents_are_loaded_together() {
    run(async {
        let finds = Arc::new(AtomicUsize::new(0));
        let counter = finds.clone();
        let cms = cms([collection("tags").field(text("name")).before_operation(
            move |args: BeforeOperationArgs| {
                if args.operation == cargohold::HookOperation::Read {
                    counter.fetch_add(1, Relaxed);
                }
            },
        )])
        .await;
        for name in ["a", "b", "c"] {
            create(&cms, "tags", document! { "name": name }).await;
        }
        let req = cms.request(RequestOptions::default());
        let load = |id: i64| Load::new("tags", id).depth(0);
        let docs = load_all(&req, [load(2), load(1), load(9), load(2)]).await;
        let names: Vec<_> = docs
            .iter()
            .map(|doc| doc.as_ref().map(|doc| &doc["name"]))
            .collect();
        assert_eq!(
            names,
            [
                Some(&json!("b")),
                Some(&json!("a")),
                None,
                Some(&json!("b"))
            ]
        );
        assert_eq!(finds.load(Relaxed), 1);

        load_all(&req, [load(1), load(9)]).await;
        assert_eq!(finds.load(Relaxed), 1);
        load_all(&req, [load(3), load(1).depth(1)]).await;
        assert_eq!(finds.load(Relaxed), 3);

        let page = |req: Req| async move {
            let find = Find::new("tags").pagination(false);
            req.data_loader.find(&req, find).await.unwrap().docs.len()
        };
        assert_eq!((page(req.clone()).await, page(req).await), (3, 3));
        assert_eq!(finds.load(Relaxed), 4);
    });
}

#[test]
fn relations_are_filled_up_to_the_depth() {
    run(async {
        let cms = cms([
            collection("people")
                .field(text("name"))
                .field(relationship("friend", "people")),
            collection("posts")
                .field(relationship("author", "people"))
                .field(
                    relationship("readers", "people")
                        .has_many(true)
                        .max_depth(1),
                )
                .field(relationship("any", ["people", "posts"]).has_many(true))
                .field(text("authorName").virtual_path("author.name"))
                .field(text("friendName").virtual_path("author.friend.name"))
                .field(
                    text("readerNames")
                        .has_many(true)
                        .virtual_path("readers.name"),
                ),
        ])
        .await;
        let ada = create(&cms, "people", document! { "name": "Ada" }).await;
        let ben = create(&cms, "people", document! { "name": "Ben", "friend": ada }).await;
        let data = document! {
            "author": ben,
            "readers": [ada, ben, 99],
            "any": [{ "relationTo": "people", "value": ada }],
        };
        let post = create(&cms, "posts", data).await;
        let find = async |depth: i64| {
            let page = cms
                .find(Find::new("posts").depth(depth).override_access(true))
                .await;
            page.unwrap().docs.remove(0)
        };

        let doc = find(0).await;
        assert_eq!((&doc["id"], &doc["author"]), (&post, &ben));
        assert_eq!(doc["readers"], json!([ada, ben, 99]));
        assert_eq!(
            (&doc["authorName"], &doc["friendName"]),
            (&"Ben".into(), &"Ada".into())
        );
        assert_eq!(doc["readerNames"], json!(["Ada", "Ben"]));

        let doc = find(2).await;
        assert_eq!(doc["author"]["friend"]["name"], "Ada");
        assert_eq!(
            doc["readers"][1],
            json!({ "id": ben, "name": "Ben", "friend": ada })
        );
        assert_eq!(doc["readers"][2], 99);
        assert_eq!(doc["any"][0]["relationTo"], "people");
        assert_eq!(doc["any"][0]["value"]["name"], "Ada");
        assert_eq!(find(1).await["author"]["friend"], ada);
    });
}

#[test]
fn users_do_not_share_documents() {
    run(async {
        let notes = collection("notes")
            .read_access(|args: AccessArgs| args.user().is_some())
            .field(number("count"));
        let cms = cms([notes]).await;
        create(&cms, "notes", document! { "count": 1 }).await;
        let user = User::new("users", document! { "id": 1 });
        let req = cms.request(RequestOptions {
            user: Some(Some(user)),
            ..RequestOptions::default()
        });
        let anonymous = req.with(|req| req.user = None);
        let load = || Load::new("notes", 1);
        assert!(req.data_loader.load(&req, load()).await.unwrap().is_some());
        assert!(
            req.data_loader
                .load(&anonymous, load())
                .await
                .unwrap()
                .is_none()
        );
    });
}

#[test]
fn every_waiter_hears_of_an_error() {
    run(async {
        let notes = collection("notes")
            .before_operation(|_| -> Result<(), Error> { Err(Error::internal("No.")) });
        let cms = cms([
            notes,
            collection("posts").field(group("meta").field(text("a"))),
        ])
        .await;
        let req = cms.request(RequestOptions::default());
        let load = |id: i64| {
            let req = req.clone();
            tokio::spawn(async move { req.data_loader.load(&req, Load::new("notes", id)).await })
        };
        for task in [load(1), load(2), load(1)] {
            assert_eq!(task.await.unwrap().unwrap_err().message, "No.");
        }
    });
}

#[test]
fn documents_that_wait_for_other_ones_are_loaded() {
    run(async {
        let cms = cms([collection("posts")
            .field(text("title"))
            .field(relationship("parent", "posts"))])
        .await;
        let first = create(&cms, "posts", document! { "title": "a" }).await;
        create(&cms, "posts", document! { "title": "b", "parent": first }).await;
        let req = cms.request(RequestOptions::default());
        let load = |id: i64, depth| Load {
            current_depth: Some(depth),
            depth: Some(2),
            ..Load::new("posts", id)
        };
        let docs = load_all(&req, [load(2, 1), load(1, 2)]);
        let docs = tokio::time::timeout(Duration::from_secs(5), docs)
            .await
            .unwrap();
        assert_eq!(docs[0].as_ref().unwrap()["parent"]["title"], "a");
        assert_eq!(docs[1].as_ref().unwrap()["title"], "a");
    });
}

#[test]
fn documents_of_an_updated_global_fall_back_to_the_default_language() {
    run(async {
        let global = Global::new("menu").field(relationship("page", "pages"));
        let config = Config::new("secret", Memory)
            .localization(Localization::new(["en", "de"].map(Into::into), "en"))
            .collection(collection("pages").field(text("title").localized()))
            .global(global);
        let cms = start(config).await.unwrap();
        let page = create(&cms, "pages", document! { "title": "Home" }).await;
        let menu = document! { "page": page };
        let update = |data| {
            UpdateGlobal::new("menu", data)
                .override_access(true)
                .depth(1)
        };
        cms.update_global(update(menu)).await.unwrap();
        let menu = cms.update_global(update(document! {}).locale("de")).await;
        assert_eq!(menu.unwrap()["page"]["title"], "Home");
    });
}

#[test]
fn documents_are_read_in_the_context_of_their_own_request() {
    run(async {
        let cms = cms([collection("posts")
            .field(text("reader").virtual_field())
            .after_read(|args: ReadHookArgs| {
                let mut doc = args.doc;
                let reader = args.req.context.get("reader").unwrap_or_default();
                doc.insert("reader".into(), reader);
                Some(doc)
            })])
        .await;
        for _ in 0..4 {
            create(&cms, "posts", document! {}).await;
        }
        let req = cms.request(RequestOptions::default());
        let readers = ["a", "b"].map(|name| {
            let context = Context::default();
            context.set("reader", name);
            req.with(|req| req.context = context)
        });
        let load = |id: i64, reader: usize| -> BoxFuture<'_, _> {
            let load = Load::new("posts", id).depth(reader as i64);
            let req = &readers[reader];
            Box::pin(async move { req.data_loader.load(req, load).await })
        };
        join_all([load(1, 0), load(2, 1)]).await.unwrap();
        let docs = join_all([load(4, 1), load(3, 0)]).await.unwrap();
        let docs = docs.iter().map(|doc| &doc.as_ref().unwrap()["reader"]);
        assert!(docs.eq(["b", "a"]));
    });
}
