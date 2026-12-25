use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use cargohold::{
    Access, AccessArgs, AfterChangeArgs, BeforeChangeArgs, BeforeOperationArgs, BeforeValidateArgs,
    Cms, Collection, CollectionVersions, Config, CountVersions, Create, Document, DocumentExt,
    Drafts, FieldHookArgs, FindVersionById, FindVersions, HookOperation, Id, LocalApi, Locale,
    Localization, Memory, ReadHookArgs, RequestOptions, RestoreVersion, Select, UpdateById, User,
    Value, db, db::DbContext, document, field, group, json, relationship, select, start, text,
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

fn drafts() -> CollectionVersions {
    CollectionVersions::new().drafts(Drafts::new())
}

fn posts() -> Collection {
    Collection::new("posts")
        .field(text("title"))
        .versions(drafts())
}

async fn create(cms: &Cms, data: Document) -> Id {
    let args = Create::new("posts", data).override_access(true);
    cms.create(args).await.unwrap().id().unwrap()
}

async fn update(cms: &Cms, id: &Id, data: Document) {
    tokio::time::sleep(Duration::from_millis(2)).await;
    let args = UpdateById::new("posts", id.clone(), data).override_access(true);
    cms.update_by_id(args).await.unwrap();
}

async fn versions(cms: &Cms) -> Vec<Document> {
    let args = FindVersions::new("posts").override_access(true).sort("id");
    cms.find_versions(args).await.unwrap().docs
}

async fn stored(cms: &Cms) -> Document {
    let args = db::FindOne::new("posts");
    let doc = cms.db.find_one(&DbContext::default(), args).await;
    doc.unwrap().unwrap()
}

fn titles(versions: &[Document]) -> Vec<&str> {
    let title = |version| Document::at(version, "version.title")?.as_str();
    versions.iter().filter_map(title).collect()
}

fn user(name: &str) -> RequestOptions {
    RequestOptions {
        user: Some(Some(User::new(
            "users",
            document! { "id": 1, "name": name },
        ))),
        ..RequestOptions::default()
    }
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn add(&self, entry: impl Into<String>) {
        self.0.lock().unwrap().push(entry.into());
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

#[test]
fn versions_are_found_and_counted() {
    run(async {
        let cms = cms([posts()]).await;
        for title in ["a", "b", "c"] {
            create(&cms, document! { "title": title }).await;
        }
        let find = || FindVersions::new("posts").override_access(true);
        let page = cms.find_versions(find().sort("-version.title").limit(2));
        let page = page.await.unwrap();
        assert_eq!(titles(&page.docs), ["c", "b"]);
        assert_eq!((page.info.total_docs, page.info.total_pages), (3, 2));

        let only = field("version.title").equals("b");
        let page = cms.find_versions(find().filter(only.clone())).await;
        assert_eq!(titles(&page.unwrap().docs), ["b"]);
        let count = CountVersions::new("posts").override_access(true);
        let count = cms.count_versions(count.filter(only)).await.unwrap();
        assert_eq!(count.total_docs, 1);

        let unknown = find().filter(field("version.nothing").equals(1));
        assert!(
            cms.find_versions(unknown)
                .await
                .unwrap_err()
                .is("QueryError")
        );
    });
}

#[test]
fn a_collection_without_versions_has_none() {
    run(async {
        let cms = cms([posts().versions(false)]).await;
        let find = FindVersions::new("posts").override_access(true);
        assert!(cms.find_versions(find).await.unwrap_err().is("NotFound"));
        let one = || FindVersionById::new("posts", 1).override_access(true);
        assert!(
            cms.find_version_by_id(one())
                .await
                .unwrap_err()
                .is("NotFound")
        );
        let quiet = cms.find_version_by_id(one().disable_errors(true)).await;
        assert_eq!(quiet.unwrap(), None);
    });
}

#[test]
fn versions_follow_the_rule_for_reading() {
    run(async {
        let posts = posts().read_access(|args: AccessArgs| match args.user() {
            Some(user) if user.text("name") == Some("admin") => true.into(),
            Some(_) => Access::Where(field("title").equals("open")),
            None => false.into(),
        });
        let cms = cms([posts]).await;
        create(&cms, document! { "title": "open" }).await;
        create(&cms, document! { "title": "closed" }).await;
        let all = versions(&cms).await;
        let [open, closed] = [0, 1].map(|index: usize| all[index].id().unwrap());

        let find = |request| FindVersions::new("posts").sort("id").request(request);
        let visible = cms.find_versions(find(user("admin"))).await.unwrap();
        assert_eq!(titles(&visible.docs), ["open", "closed"]);
        let visible = cms.find_versions(find(user("reader"))).await.unwrap();
        assert_eq!(titles(&visible.docs), ["open"]);
        let refused = cms.find_versions(find(RequestOptions::default())).await;
        assert!(refused.unwrap_err().is("Forbidden"));

        let count = |request| CountVersions::new("posts").request(request);
        let total = cms.count_versions(count(user("reader"))).await.unwrap();
        assert_eq!(total.total_docs, 1);
        let quiet = count(RequestOptions::default()).disable_errors(true);
        assert_eq!(cms.count_versions(quiet).await.unwrap().total_docs, 0);

        let one = |id: &Id, name| FindVersionById::new("posts", id.clone()).request(user(name));
        let found = cms.find_version_by_id(one(&open, "reader")).await.unwrap();
        assert_eq!(found.unwrap().at("version.title"), Some(&"open".into()));
        let refused = cms.find_version_by_id(one(&closed, "reader")).await;
        assert!(refused.unwrap_err().is("Forbidden"));
        let missing = cms.find_version_by_id(one(&99.into(), "admin")).await;
        assert!(missing.unwrap_err().is("NotFound"));
    });
}

#[test]
fn the_rule_for_reading_gets_the_id_of_the_document() {
    run(async {
        let log = Log::default();
        let seen = log.clone();
        let posts = posts().read_access(move |args: AccessArgs| {
            seen.add(format!("{:?}", args.id));
            true
        });
        let cms = cms([posts]).await;
        create(&cms, document! { "title": "a" }).await;
        let id = create(&cms, document! { "title": "b" }).await;
        update(&cms, &id, document! { "title": "c" }).await;
        log.take();
        let newest = versions(&cms).await.last().unwrap().id().unwrap();
        assert_ne!(newest, id);

        let one = || FindVersionById::new("posts", newest.clone());
        let version = cms.find_version_by_id(one()).await.unwrap().unwrap();
        assert_eq!(version["parent"], Value::from(id.clone()));
        assert_eq!(log.take(), [format!("{:?}", Some(&id))]);

        let selects = |names: &[&str]| one().select(Select::include(names.iter().copied()));
        let version = cms.find_version_by_id(selects(&["version"])).await;
        assert!(!version.unwrap().unwrap().contains_key("parent"));
        let version = cms.find_version_by_id(selects(&["parent"])).await;
        assert_eq!(version.unwrap().unwrap()["parent"], Value::from(id));
    });
}

#[test]
fn an_own_rule_for_versions_gets_the_id_of_the_version() {
    run(async {
        let log = Log::default();
        let seen = log.clone();
        let posts = posts()
            .read_access(|_: AccessArgs| false)
            .read_versions_access(move |args: AccessArgs| {
                seen.add(format!("{:?}", args.id));
                Access::Where(field("version.title").equals("b"))
            });
        let cms = cms([posts]).await;
        let id = create(&cms, document! { "title": "a" }).await;
        update(&cms, &id, document! { "title": "b" }).await;
        let page = cms.find_versions(FindVersions::new("posts")).await.unwrap();
        assert_eq!(titles(&page.docs), ["b"]);
        log.take();
        let version = page.docs[0].id().unwrap();
        let args = FindVersionById::new("posts", version.clone());
        assert!(cms.find_version_by_id(args).await.unwrap().is_some());
        assert_eq!(log.take(), [format!("{:?}", Some(version))]);
    });
}

#[test]
fn versions_of_trashed_documents_are_hidden() {
    run(async {
        let cms = cms([posts().trash(true)]).await;
        let id = create(&cms, document! { "title": "a" }).await;
        update(
            &cms,
            &id,
            document! { "deletedAt": "2026-01-01T00:00:00.000Z" },
        )
        .await;
        assert_eq!(versions(&cms).await.len(), 1);
        let all = FindVersions::new("posts").override_access(true).trash(true);
        let all = cms.find_versions(all.sort("id")).await.unwrap().docs;
        assert_eq!(all.len(), 2);

        let trashed = all[1].id().unwrap();
        let one = || FindVersionById::new("posts", trashed.clone()).override_access(true);
        assert!(
            cms.find_version_by_id(one())
                .await
                .unwrap_err()
                .is("NotFound")
        );
        assert!(
            cms.find_version_by_id(one().trash(true))
                .await
                .unwrap()
                .is_some()
        );

        let restore = RestoreVersion::new("posts", all[0].id().unwrap()).override_access(true);
        let refused = cms.restore_version(restore).await.unwrap_err();
        assert_eq!(refused.status, 403);
        assert_eq!(
            refused.message,
            format!(
                "Cannot restore a version of a trashed document (ID: {id}). Restore the document first."
            )
        );
    });
}

#[test]
fn hooks_see_the_document_in_the_version() {
    run(async {
        let log = Log::default();
        let seen = [log.clone(), log.clone(), log.clone(), log.clone()];
        let [before, read, after, field_log] = seen;
        let posts = Collection::new("posts")
            .field(text("title").after_read(move |args: FieldHookArgs| {
                field_log.add(format!("field {}", args.find_many));
                args.value
            }))
            .versions(drafts())
            .before_operation(move |args: BeforeOperationArgs| {
                if args.operation == HookOperation::Read {
                    before.add("operation");
                }
                None
            })
            .before_read(move |args: ReadHookArgs| {
                read.add(format!("before {}", args.doc["title"]));
                None
            })
            .after_read(move |mut args: ReadHookArgs| {
                after.add(format!("after {}", args.find_many));
                args.doc.insert("title".into(), "changed".into());
                Some(args.doc)
            });
        let cms = cms([posts]).await;
        create(&cms, document! { "title": "a" }).await;
        log.take();
        let found = versions(&cms).await;
        assert_eq!(titles(&found), ["changed"]);
        assert_eq!(
            log.take(),
            ["operation", "before \"a\"", "field true", "after true"]
        );
        let one = FindVersionById::new("posts", found[0].id().unwrap()).override_access(true);
        cms.find_version_by_id(one).await.unwrap();
        assert_eq!(
            log.take(),
            ["operation", "before \"a\"", "field false", "after false"]
        );
    });
}

#[test]
fn virtual_fields_work_inside_a_version() {
    run(async {
        let authors = Collection::new("authors").field(text("name"));
        let posts = Collection::new("posts")
            .field(relationship("author", "authors"))
            .field(text("authorName").virtual_path("author.name"))
            .field(group("meta").field(text("note")))
            .versions(drafts());
        let cms = cms([authors, posts]).await;
        let author = Create::new("authors", document! { "name": "Ann" }).override_access(true);
        let author = cms.create(author).await.unwrap()["id"].clone();
        create(
            &cms,
            document! { "author": author, "meta": { "note": "x" } },
        )
        .await;
        let select: Select = serde_json::from_value(json!({
            "version": { "authorName": true }
        }))
        .unwrap();
        let args = FindVersions::new("posts")
            .override_access(true)
            .select(select);
        let found = cms.find_versions(args).await.unwrap().docs.remove(0);
        assert_eq!(found.at("version.authorName"), Some(&"Ann".into()));
        assert_eq!(found.at("version.meta"), None);
    });
}

#[test]
fn a_restored_version_is_published_again() {
    run(async {
        let cms = cms([posts()]).await;
        let data = document! { "title": "a", "_status": "published" };
        let id = create(&cms, data).await;
        update(&cms, &id, document! { "title": "b" }).await;
        let first = versions(&cms).await[0].id().unwrap();
        tokio::time::sleep(Duration::from_millis(2)).await;

        let restore = || RestoreVersion::new("posts", first.clone()).override_access(true);
        let doc = cms.restore_version(restore()).await.unwrap();
        assert_eq!(doc["title"], "a");
        assert_eq!(doc["id"], Value::from(id.clone()));
        assert_eq!(stored(&cms).await["title"], "a");
        let all = versions(&cms).await;
        assert_eq!(titles(&all), ["a", "b", "a"]);
        assert_eq!(all[2]["latest"], true);
        assert_eq!(all[2]["createdAt"], stored(&cms).await["createdAt"]);

        update(&cms, &id, document! { "title": "c" }).await;
        tokio::time::sleep(Duration::from_millis(2)).await;
        let doc = cms.restore_version(restore().draft(true)).await.unwrap();
        assert_eq!(
            (&doc["title"], &doc["_status"]),
            (&json!("a"), &json!("draft"))
        );
        assert_eq!(stored(&cms).await["title"], "c");
        let all = versions(&cms).await;
        assert_eq!(all.last().unwrap()["version"]["_status"], "draft");
    });
}

#[test]
fn restoring_asks_for_each_status_it_writes() {
    run(async {
        let log = Log::default();
        let seen = log.clone();
        let status = select("_status", ["draft", "published"]).localized();
        let posts = Collection::new("posts")
            .field(text("title").localized())
            .field(status)
            .versions(CollectionVersions::new().drafts(Drafts::new().localize_status(true)))
            .read_access(|_: AccessArgs| true)
            .update_access(move |args: AccessArgs| {
                let status = args.data.and_then(|data| data.get("_status").cloned());
                let status = status.unwrap_or_default();
                seen.add(format!("{status} {:?}", args.id));
                Access::Where(field("id").exists(status != "draft"))
            });
        let locales = ["en", "de"].map(Into::into).to_vec();
        let config = Config::new("secret", Memory)
            .localization(Localization::new(locales, "en"))
            .collection(posts);
        let cms = start(config).await.unwrap();
        let id = create(&cms, document! { "title": "a", "_status": "published" }).await;
        let update = UpdateById::new("posts", id.clone(), document! { "title": "b" })
            .locale(Locale::Code("de".into()))
            .draft(true)
            .override_access(true);
        cms.update_by_id(update).await.unwrap();
        log.take();
        let all = versions(&cms).await;
        let restore = |index: usize| RestoreVersion::new("posts", all[index].id().unwrap());

        cms.restore_version(restore(0)).await.unwrap();
        let of_post = format!("{:?}", Some(&id));
        assert_eq!(log.take(), [format!("\"published\" {of_post}")]);

        let refused = cms.restore_version(restore(1)).await.unwrap_err();
        assert!(refused.is("Forbidden"));
        assert_eq!(
            log.take(),
            [
                format!("\"published\" {of_post}"),
                format!("\"draft\" {of_post}")
            ]
        );

        let draft = restore(0).draft(true).override_access(true);
        cms.restore_version(draft).await.unwrap();
        let args = db::Find::new("posts").sort("-id").limit(1);
        let newest = cms.db.find_versions(&DbContext::default(), args).await;
        assert_eq!(
            newest.unwrap().docs[0]["version"]["_status"],
            json!({ "en": "draft", "de": "draft" })
        );
    });
}

#[test]
fn restoring_runs_the_hooks_of_an_update() {
    run(async {
        let log = Log::default();
        let [validate, change, after] = [log.clone(), log.clone(), log.clone()];
        let posts = posts()
            .before_validate(move |args: BeforeValidateArgs| {
                validate.add(format!(
                    "validate {:?} {}",
                    args.operation, args.data["title"]
                ));
                None
            })
            .before_change(move |mut args: BeforeChangeArgs| {
                args.req.context.get("isRestoringVersion")?;
                let original = args.original_doc.unwrap();
                change.add(format!("change {}", original["title"]));
                args.data.insert("title".into(), "changed".into());
                Some(args.data)
            })
            .after_change(move |args: AfterChangeArgs| {
                let previous = args.previous_doc.unwrap();
                let restoring = args.req.context.get("isRestoringVersion");
                let title = previous.get("title").cloned().unwrap_or_default();
                after.add(format!("after {} {title} {restoring:?}", args.doc["title"]));
                None
            });
        let cms = cms([posts]).await;
        let id = create(&cms, document! { "title": "a" }).await;
        update(&cms, &id, document! { "title": "b" }).await;
        log.take();
        let first = versions(&cms).await[0].id().unwrap();
        let restore = RestoreVersion::new("posts", first).override_access(true);
        let doc = cms.restore_version(restore).await.unwrap();
        assert_eq!(doc["title"], "changed");
        assert_eq!(
            log.take(),
            [
                "validate Update \"a\"",
                "change \"b\"",
                "after \"changed\" \"b\" Some(Bool(true))"
            ]
        );
    });
}

#[test]
fn a_missing_version_is_not_restored() {
    run(async {
        let cms = cms([posts()]).await;
        let restore = |id: Id| RestoreVersion::new("posts", id).override_access(true);
        let missing = cms.restore_version(restore(9.into())).await.unwrap_err();
        assert!(missing.is("NotFound"));
        let without_id = cms.restore_version(restore("".into())).await.unwrap_err();
        assert_eq!(without_id.message, "Missing ID of version to restore.");
        assert_eq!(without_id.status, 400);
    });
}
