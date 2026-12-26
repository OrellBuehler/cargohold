use std::sync::{Arc, Mutex};

use cargohold::{
    AccessArgs, BeforeOperationArgs, Cms, Collection, Config, Count, Document, Find, FindById,
    FindDistinct, HookOperation, LocalApi, Memory, OperationArgs, Populate, ReadHookArgs,
    RequestOptions, Result, Select, SelectArgs, User, Value,
    db::{self, DbContext},
    document, field, js_date_string, json, now_iso, relationship, start, text,
};

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

async fn cms(collections: impl IntoIterator<Item = Collection>) -> Cms {
    let config = collections
        .into_iter()
        .fold(Config::new("secret", Memory), Config::collection);
    start(config).await.unwrap()
}

async fn add(cms: &Cms, collection: &str, data: Document) -> Document {
    let args = db::Create::new(collection, data);
    cms.db.create(&DbContext::default(), args).await.unwrap()
}

fn titles(docs: &[Document]) -> Vec<&Value> {
    docs.iter().map(|doc| &doc["title"]).collect()
}

fn message<T: std::fmt::Debug>(result: Result<T>) -> String {
    result.unwrap_err().message.clone()
}

fn posts() -> Collection {
    Collection::new("posts")
        .versions(false)
        .trash(true)
        .read_access(|args: AccessArgs| match args.user() {
            Some(user) => (!user.contains_key("blocked")).into(),
            None => cargohold::Access::Where(field("status").equals("published")),
        })
        .field(text("title"))
        .field(text("status"))
        .field(text("token").hidden())
        .field(relationship("author", "people"))
        .field(text("authorName").virtual_path("author.name"))
}

fn people() -> Collection {
    Collection::new("people")
        .versions(false)
        .read_access(|_| field("role").equals("public"))
        .field(text("name"))
        .field(text("role"))
}

async fn filled() -> Cms {
    let cms = cms([posts(), people()]).await;
    for (title, status, deleted) in [
        ("a", "published", None),
        ("b", "draft", None),
        ("c", "published", Some(now_iso())),
        ("a", "published", None),
    ] {
        let doc = document! {
            "title": title, "status": status, "token": "secret", "deletedAt": deleted,
        };
        add(&cms, "posts", doc).await;
    }
    cms
}

#[test]
fn reads_keep_to_the_access_rule_and_the_trash() {
    run(async {
        let cms = filled().await;
        let find = |args: Find| cms.find(args.sort("id"));
        let page = find(Find::new("posts")).await.unwrap();
        assert_eq!(titles(&page.docs), ["a", "a"]);
        assert_eq!(page.info.limit, 10);
        assert!(page.docs[0].get("token").is_none());
        let page = find(Find::new("posts").trash(true)).await.unwrap();
        assert_eq!(titles(&page.docs), ["a", "c", "a"]);
        let all = Find::new("posts").override_access(true).limit(1).page(2);
        let page = find(all).await.unwrap();
        assert_eq!(titles(&page.docs), ["b"]);
        assert_eq!((page.info.total_docs, page.info.total_pages), (3, 3));

        let count = |args: Count| cms.count(args);
        assert_eq!(count(Count::new("posts")).await.unwrap().total_docs, 2);
        let args = Count::new("posts").filter(field("title").equals("b"));
        assert_eq!(count(args.clone()).await.unwrap().total_docs, 0);
        let args = args.override_access(true);
        assert_eq!(count(args).await.unwrap().total_docs, 1);
        let args = Count::new("posts").filter(field("token").equals("secret"));
        assert_eq!(
            message(count(args).await),
            "The following path cannot be queried: token"
        );

        let by_id = |id: i64| cms.find_by_id(FindById::new("posts", id));
        assert_eq!(by_id(1).await.unwrap().unwrap()["title"], "a");
        for id in [2, 3, 9] {
            assert!(by_id(id).await.unwrap_err().is("NotFound"), "{id}");
        }
        let quiet = FindById::new("posts", 2).disable_errors(true);
        assert_eq!(cms.find_by_id(quiet).await.unwrap(), None);
        let trashed = FindById::new("posts", 3).trash(true);
        assert!(cms.find_by_id(trashed).await.unwrap().is_some());
        for id in ["", "NaN"] {
            let by_id = FindById::new("posts", id).data(document! { "title": "a" });
            assert!(cms.find_by_id(by_id).await.unwrap_err().is("NotFound"));
        }
    });
}

#[test]
fn denied_reads_fail_or_find_nothing() {
    run(async {
        let cms = filled().await;
        let user = User::new("users", document! { "id": 1, "blocked": true });
        let request = RequestOptions {
            user: Some(Some(user)),
            ..RequestOptions::default()
        };
        let find = Find::new("posts").request(request.clone()).limit(5);
        let error = cms.find(find.clone()).await.unwrap_err();
        assert!(error.is("Forbidden"));
        let page = cms.find(find.disable_errors(true)).await.unwrap();
        assert!(page.docs.is_empty());
        assert_eq!((page.info.limit, page.info.total_pages), (5, 1));

        let by_id = FindById::new("posts", 1).request(request.clone());
        assert!(cms.find_by_id(by_id.clone()).await.is_err());
        let by_id = by_id.disable_errors(true);
        assert_eq!(cms.find_by_id(by_id).await.unwrap(), None);

        let count = Count::new("posts").request(request.clone());
        assert!(cms.count(count.clone()).await.is_err());
        let count = count.disable_errors(true);
        assert_eq!(cms.count(count).await.unwrap().total_docs, 0);

        let distinct = FindDistinct::new("posts", "title").request(request);
        assert!(cms.find_distinct(distinct.clone()).await.is_err());
        let distinct = distinct.disable_errors(true);
        let page = cms.find_distinct(distinct).await.unwrap();
        assert_eq!((page.values.len(), page.info.total_pages), (0, 0));
    });
}

#[test]
fn distinct_values_are_found_once() {
    run(async {
        let cms = filled().await;
        let distinct = |path: &str| {
            let args = FindDistinct::new("posts", path);
            async { cms.find_distinct(args).await }
        };
        let values = distinct("title").await.unwrap().values;
        assert_eq!(values, [document! { "title": "a" }]);
        let all = FindDistinct::new("posts", "title").override_access(true);
        assert_eq!(cms.find_distinct(all).await.unwrap().values.len(), 2);
        assert!(distinct("token").await.unwrap_err().is("Forbidden"));
        assert_eq!(
            message(distinct("missing").await),
            "Field missing was not found in the collection posts"
        );
    });
}

#[test]
fn hooks_see_the_operation_and_its_query() {
    run(async {
        let hooked = Collection::new("posts")
            .versions(false)
            .read_access(|_| field("title").not_equals("hidden"))
            .field(text("title"))
            .before_operation(|args: BeforeOperationArgs| {
                assert_eq!(args.operation, HookOperation::Read);
                match args.args {
                    OperationArgs::Find(find) => Some(find.limit(1).into()),
                    args => Some(args),
                }
            })
            .before_read(|mut args: ReadHookArgs| {
                args.doc.insert("before".into(), args.find_many.into());
                args.doc
            })
            .after_read(|mut args: ReadHookArgs| {
                args.doc.insert("many".into(), args.find_many.into());
                args.doc.insert("query".into(), json!(args.query));
                args.doc
            });
        let cms = cms([hooked]).await;
        for title in ["a", "b"] {
            add(&cms, "posts", document! { "title": title }).await;
        }
        let page = cms.find(Find::new("posts").sort("id")).await.unwrap();
        assert_eq!(titles(&page.docs), ["a"]);
        assert_eq!(page.docs[0]["before"], false);
        assert_eq!(page.docs[0]["many"], true);
        let doc = cms.find_by_id(FindById::new("posts", 1)).await.unwrap();
        let doc = doc.unwrap();
        assert_eq!(doc["many"], false);
        assert_eq!(
            doc["query"],
            json!({ "and": [
                { "id": { "equals": 1 } },
                { "title": { "not_equals": "hidden" } },
            ] })
        );
    });
}

async fn drafts() -> Cms {
    let collection = Collection::new("posts")
        .drafts(true)
        .read_access(|args: AccessArgs| match args.user() {
            Some(_) => cargohold::Access::Allow,
            None => cargohold::Access::Where(field("_status").equals("published")),
        })
        .field(text("title"));
    let cms = cms([collection]).await;
    let context = DbContext::default();
    for (title, draft) in [("a", Some("a2")), ("b", None)] {
        let doc = document! { "title": title, "_status": "published" };
        let doc = add(&cms, "posts", doc).await;
        let Some(draft) = draft else { continue };
        let data = document! { "title": draft, "_status": "draft" };
        let version = db::CreateVersion::new("posts", doc["id"].as_i64().unwrap(), data)
            .created_at(now_iso())
            .updated_at(now_iso());
        cms.db.create_version(&context, version).await.unwrap();
    }
    cms
}

#[test]
fn drafts_replace_published_documents() {
    run(async {
        let cms = drafts().await;
        let admin = RequestOptions {
            user: Some(Some(User::new("users", document! { "id": 1 }))),
            ..RequestOptions::default()
        };
        let find = |draft: bool| cms.find(Find::new("posts").draft(draft).override_access(true));
        assert_eq!(titles(&find(false).await.unwrap().docs), ["b", "a"]);
        assert_eq!(titles(&find(true).await.unwrap().docs), ["a2"]);

        let by_id = |id: i64, draft: bool, request: &RequestOptions| {
            let args = FindById::new("posts", id).draft(draft);
            let args = args.disable_errors(true).request(request.clone());
            async { cms.find_by_id(args).await.unwrap() }
        };
        let title = |doc: Option<Document>| doc.map(|doc| doc["title"].clone());
        let visitor = RequestOptions::default();
        assert_eq!(title(by_id(1, true, &admin).await), Some("a2".into()));
        assert_eq!(title(by_id(1, false, &admin).await), Some("a".into()));
        assert_eq!(title(by_id(2, true, &admin).await), Some("b".into()));
        assert_eq!(title(by_id(1, true, &visitor).await), None);
        assert_eq!(title(by_id(1, false, &visitor).await), Some("a".into()));

        let known = document! { "id": 1, "title": "known" };
        let args = FindById::new("posts", 1).data(known).draft(true);
        let doc = cms.find_by_id(args.clone().request(admin)).await.unwrap();
        assert_eq!(doc.unwrap()["title"], "a2");
        let doc = cms.find_by_id(args).await.unwrap();
        assert_eq!(doc.unwrap()["title"], "known");
    });
}

#[test]
fn locks_of_other_users_are_shown() {
    run(async {
        let locks = Collection::new("payload-locked-documents")
            .versions(false)
            .timestamps(false)
            .read_access(|_| true)
            .field(relationship("document", ["posts"]).max_depth(0))
            .field(relationship("user", ["users"]))
            .field(cargohold::date("updatedAt"));
        let cms = cms([posts(), people(), locks]).await;
        for (id, updated) in [(1, now_iso()), (2, js_date_string(0))] {
            let post = document! { "title": "a", "status": "published" };
            add(&cms, "posts", post).await;
            let lock = document! {
                "document": { "relationTo": "posts", "value": id },
                "user": { "relationTo": "users", "value": 7 },
                "updatedAt": updated,
            };
            add(&cms, "payload-locked-documents", lock).await;
        }
        let args = Find::new("posts").sort("id").include_lock_status(true);
        let docs = cms.find(args).await.unwrap().docs;
        let status: Vec<_> = docs
            .iter()
            .map(|doc| (doc["_isLocked"].clone(), doc["_userEditing"].clone()))
            .collect();
        assert_eq!(
            status,
            [(true.into(), 7.into()), (false.into(), Value::Null)]
        );
        let args = FindById::new("posts", 1).include_lock_status(true);
        let doc = cms.find_by_id(args).await.unwrap().unwrap();
        assert_eq!(doc["_userEditing"], 7);
    });
}

#[test]
fn a_select_function_gets_the_operation_and_the_user() {
    run(async {
        let calls = Arc::new(Mutex::new(Vec::new()));
        let seen = calls.clone();
        let collection = people().select(move |args: SelectArgs| {
            let user = args
                .req
                .user
                .as_ref()
                .and_then(|user| user.get("email").cloned());
            seen.lock()
                .unwrap()
                .push((args.operation, args.select, user));
            None
        });
        let cms = cms([collection]).await;
        add(&cms, "people", document! { "name": "a", "role": "public" }).await;
        let user = User::new("users", document! { "email": "a@example.com" });
        let request = RequestOptions {
            user: Some(Some(user)),
            ..RequestOptions::default()
        };
        let args = Find::new("people").select(Select::include(["name"]));
        let _ = cms.find(args.request(request)).await;
        let selected = Select::include(["name"]);
        assert_eq!(
            *calls.lock().unwrap(),
            [(
                HookOperation::Read,
                Some(selected),
                Some("a@example.com".into())
            )]
        );
    });
}

#[test]
fn a_page_loads_its_related_documents_with_one_query() {
    run(async {
        let finds = Arc::new(Mutex::new(0));
        let seen = finds.clone();
        let people = people().before_operation(move |args: BeforeOperationArgs| {
            *seen.lock().unwrap() += 1;
            args.args
        });
        let posts = Collection::new("posts")
            .versions(false)
            .read_access(|_| true)
            .field(relationship("author", "people"));
        let cms = cms([posts, people]).await;
        for (name, role) in [("a", "public"), ("b", "private")] {
            let person = document! { "name": name, "role": role };
            add(&cms, "people", person).await;
        }
        for author in [1, 2, 1] {
            add(&cms, "posts", document! { "author": author }).await;
        }
        let args = Find::new("posts").sort("id").depth(1);
        let docs = cms.find(args.clone()).await.unwrap().docs;
        let names: Vec<_> = docs.iter().map(|doc| doc["author"].get("name")).collect();
        assert_eq!(names, [Some(&json!("a")), None, Some(&json!("a"))]);
        assert_eq!(docs[1]["author"], 2);
        assert_eq!(*finds.lock().unwrap(), 1);

        let populate = [("people".into(), Select::include(["role"]))];
        let args = args.populate(Populate::from(populate));
        let docs = cms.find(args).await.unwrap().docs;
        assert_eq!(docs[0]["author"], json!({ "id": 1, "role": "public" }));

        let args = FindDistinct::new("posts", "author").depth(1);
        let values = cms.find_distinct(args).await.unwrap().values;
        assert_eq!(values.len(), 2);
        assert_eq!(values[0]["author"]["name"], "a");
        assert_eq!(values[1]["author"], 2);
        assert_eq!(*finds.lock().unwrap(), 3);
    });
}

#[test]
fn selected_fields_are_returned_with_the_id() {
    run(async {
        let cms = cms([people()]).await;
        add(&cms, "people", document! { "name": "a", "role": "public" }).await;
        let args = Find::new("people").limit(1);
        let find = async |select: Select| {
            let page = cms.find(args.clone().select(select)).await.unwrap();
            page.docs.into_iter().next().unwrap()
        };
        assert_eq!(
            find(Select::include(["name"])).await,
            document! { "id": 1, "name": "a" }
        );
        let doc = find(Select::exclude(["name"])).await;
        assert!(doc.contains_key("role") && !doc.contains_key("name"));
    });
}

#[test]
fn the_later_of_two_versions_with_the_same_time_wins() {
    run(async {
        let cms = drafts().await;
        for title in ["x", "y"] {
            let data = document! { "title": title, "_status": "draft" };
            let version = db::CreateVersion::new("posts", 2, data)
                .created_at("2030-01-01T00:00:00.000Z")
                .updated_at("2030-01-01T00:00:00.000Z");
            let context = DbContext::default();
            cms.db.create_version(&context, version).await.unwrap();
        }
        let doc = document! { "id": 2, "title": "b" };
        let args = FindById::new("posts", 2).data(doc).draft(true);
        let args = args.override_access(true);
        let doc = cms.find_by_id(args).await.unwrap().unwrap();
        assert_eq!(doc["title"], "y");
    });
}
