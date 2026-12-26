mod common;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use cargohold::{
    Access, AccessArgs, AfterChangeArgs, Autosave, BeforeChangeArgs, BeforeValidateArgs, Cms,
    Collection, CollectionVersions, Config, Create, Document, DocumentExt, Drafts, Field,
    FieldHookArgs, FindGlobal, FindGlobalVersions, FindVersionById, FindVersions, Global,
    GlobalAfterChangeArgs, GlobalBeforeValidateArgs, GlobalVersions, Id, LocalApi, Memory,
    RestoreGlobalVersion, RestoreVersion, UpdateById, UpdateGlobal, Validate, ValidateGlobal,
    document, field, slug, start, text,
};
use common::watch;

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

async fn pause() {
    tokio::time::sleep(Duration::from_millis(2)).await;
}

fn posts(versions: CollectionVersions) -> Collection {
    Collection::new("posts")
        .field(text("title"))
        .versions(versions)
}

fn menu(versions: GlobalVersions) -> Global {
    Global::new("menu").field(text("title")).versions(versions)
}

async fn cms(collection: Collection, global: Global) -> Cms {
    let config = Config::new("secret", Memory)
        .collection(collection)
        .global(global);
    start(config).await.unwrap()
}

fn titled(title: &str) -> Document {
    document! { "title": title }
}

async fn create(cms: &Cms, data: Document) -> Id {
    let args = Create::new("posts", data).override_access(true);
    cms.create(args).await.unwrap().id().unwrap()
}

fn update(id: &Id, data: Document) -> UpdateById {
    UpdateById::new("posts", id.clone(), data).override_access(true)
}

fn update_menu(data: Document) -> UpdateGlobal {
    UpdateGlobal::new("menu", data).override_access(true)
}

async fn versions(cms: &Cms) -> Vec<Document> {
    let args = FindVersions::new("posts").override_access(true).sort("id");
    cms.find_versions(args).await.unwrap().docs
}

async fn menu_versions(cms: &Cms) -> Vec<Document> {
    let args = FindGlobalVersions::new("menu").override_access(true);
    let page = cms.find_global_versions(args.sort("id")).await;
    page.unwrap().docs
}

fn titles(versions: &[Document]) -> Vec<&str> {
    let title = |version| Document::at(version, "version.title")?.as_str();
    versions.iter().filter_map(title).collect()
}

#[test]
fn restoring_keeps_the_limit_of_versions() {
    run(async {
        let cms = cms(
            posts(CollectionVersions::new().max_per_doc(2)),
            menu(GlobalVersions::new().max(2)),
        )
        .await;
        let id = create(&cms, titled("a")).await;
        cms.update_global(update_menu(titled("a"))).await.unwrap();
        pause().await;
        cms.update_by_id(update(&id, titled("b"))).await.unwrap();
        cms.update_global(update_menu(titled("b"))).await.unwrap();
        pause().await;

        let first = versions(&cms).await[0].id().unwrap();
        let restore = RestoreVersion::new("posts", first).override_access(true);
        cms.restore_version(restore).await.unwrap();
        assert_eq!(titles(&versions(&cms).await), ["b", "a"]);

        let first = menu_versions(&cms).await[0].id().unwrap();
        let restore = RestoreGlobalVersion::new("menu", first).override_access(true);
        cms.restore_global_version(restore).await.unwrap();
        assert_eq!(titles(&menu_versions(&cms).await), ["b", "a"]);
    });
}

#[test]
fn a_version_is_added_when_the_latest_cannot_be_changed() {
    run(async {
        let drafts = || Drafts::new().autosave(Autosave::default());
        let cms = cms(
            posts(CollectionVersions::new().drafts(drafts())),
            menu(GlobalVersions::new().drafts(drafts())),
        )
        .await;
        let (cms, db) = watch(&cms);
        let id = create(&cms, titled("a")).await;
        let save = |title| update(&id, titled(title)).autosave(true).draft(true);
        let save_menu = |title| update_menu(titled(title)).autosave(true).draft(true);
        for title in ["b", "c"] {
            pause().await;
            cms.update_by_id(save(title)).await.unwrap();
            cms.update_global(save_menu(title)).await.unwrap();
        }
        assert_eq!(titles(&versions(&cms).await), ["a", "c"]);
        assert_eq!(titles(&menu_versions(&cms).await), ["c"]);

        pause().await;
        db.fail("update_version", "The version is being changed.");
        let doc = cms.update_by_id(save("d")).await.unwrap();
        assert_eq!(doc["title"], "d");
        assert_eq!(titles(&versions(&cms).await), ["a", "c", "d"]);
        db.fail("update_global_version", "The version is being changed.");
        cms.update_global(save_menu("d")).await.unwrap();
        assert_eq!(titles(&menu_versions(&cms).await), ["c", "d"]);

        pause().await;
        db.fail("update_version", "The version is being changed.");
        db.fail("create_version", "The connection is lost.");
        let error = cms.update_by_id(save("e")).await.unwrap_err();
        assert_eq!(error.message, "The connection is lost.");
    });
}

#[test]
fn a_write_is_kept_when_old_versions_cannot_be_deleted() {
    run(async {
        let cms = cms(
            posts(CollectionVersions::new().max_per_doc(1)),
            menu(GlobalVersions::new().max(1)),
        )
        .await;
        let (cms, db) = watch(&cms);
        let id = create(&cms, titled("a")).await;
        cms.update_global(update_menu(titled("a"))).await.unwrap();
        pause().await;
        db.fail("delete_versions", "The versions are being read.");
        db.fail("delete_global_versions", "The versions are being read.");
        cms.update_by_id(update(&id, titled("b"))).await.unwrap();
        cms.update_global(update_menu(titled("b"))).await.unwrap();
        assert_eq!(titles(&versions(&cms).await), ["a", "b"]);
        assert_eq!(titles(&menu_versions(&cms).await), ["a", "b"]);
        pause().await;
        cms.update_by_id(update(&id, titled("c"))).await.unwrap();
        cms.update_global(update_menu(titled("c"))).await.unwrap();
        assert_eq!(titles(&versions(&cms).await), ["c"]);
        assert_eq!(titles(&menu_versions(&cms).await), ["c"]);
    });
}

#[test]
fn an_update_reads_a_global_once() {
    run(async {
        let cms = cms(
            posts(CollectionVersions::new()),
            Global::new("menu").field(text("title")).versions(false),
        )
        .await;
        let (cms, db) = watch(&cms);
        for title in ["a", "b"] {
            db.clear();
            cms.update_global(update_menu(titled(title))).await.unwrap();
            assert_eq!(db.count("find_global"), 1);
        }
    });
}

#[test]
fn a_version_is_read_once_when_the_rule_has_no_condition() {
    run(async {
        let posts = posts(CollectionVersions::new()).read_access(|args: AccessArgs| {
            match args.req.context.get("isFiltered") {
                Some(_) => Access::Where(field("title").equals("b")),
                None => Access::Allow,
            }
        });
        let mut config = Config::new("secret", Memory).collection(posts);
        let base = &mut config.settings.base_access.collections;
        *base = std::mem::take(base).read_versions(|args: AccessArgs| args.id != Some(1.into()));
        let (cms, db) = watch(&start(config).await.unwrap());
        for title in ["a", "b"] {
            create(&cms, titled(title)).await;
        }
        let all = versions(&cms).await;
        let find = |index: usize| {
            FindVersionById::new("posts", all[index].id().unwrap()).disable_errors(true)
        };
        assert_eq!(all[0].id(), Some(1.into()));

        db.clear();
        assert!(cms.find_version_by_id(find(0)).await.unwrap().is_none());
        assert!(cms.find_version_by_id(find(1)).await.unwrap().is_some());
        assert_eq!(db.count("find_versions"), 2);

        db.clear();
        let filtered = find(1).context(document! { "isFiltered": true });
        assert!(cms.find_version_by_id(filtered).await.unwrap().is_some());
        assert_eq!(db.count("find_versions"), 2);
    });
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<(&'static str, bool)>>>);

impl Log {
    fn add(&self, stage: &'static str) -> impl Fn(bool) + Send + Sync + 'static {
        let log = self.0.clone();
        move |draft| log.lock().unwrap().push((stage, draft))
    }

    fn take(&self, draft: bool) -> Vec<&'static str> {
        let calls = std::mem::take(&mut *self.0.lock().unwrap());
        assert!(calls.iter().all(|(_, seen)| *seen == draft), "{calls:?}");
        calls.into_iter().map(|(stage, _)| stage).collect()
    }
}

fn logged_title(log: &Log) -> Field {
    let [validate, change, after] =
        ["field validate", "field change", "field after"].map(|stage| log.add(stage));
    text("title")
        .before_validate(move |args: FieldHookArgs| validate(args.draft))
        .before_change(move |args: FieldHookArgs| change(args.draft))
        .after_change(move |args: FieldHookArgs| after(args.draft))
        .into()
}

const BEFORE: [&str; 4] = ["field validate", "validate", "change", "field change"];
const ALL: [&str; 6] = [
    "field validate",
    "validate",
    "change",
    "field change",
    "field after",
    "after",
];

#[test]
fn hooks_of_a_collection_know_if_a_draft_is_saved() {
    run(async {
        let log = Log::default();
        let [validate, change, after] = ["validate", "change", "after"].map(|stage| log.add(stage));
        let posts = Collection::new("posts")
            .field(logged_title(&log))
            .versions(CollectionVersions::new().drafts(true))
            .before_validate(move |args: BeforeValidateArgs| validate(args.draft))
            .before_change(move |args: BeforeChangeArgs| change(args.draft))
            .after_change(move |args: AfterChangeArgs| after(args.draft));
        let cms = cms(posts, menu(GlobalVersions::new())).await;

        let args = Create::new("posts", titled("a")).draft(true);
        let id = cms.create(args.override_access(true)).await.unwrap();
        let id = id.id().unwrap();
        assert_eq!(log.take(true), ALL);
        cms.update_by_id(update(&id, titled("b")).draft(true))
            .await
            .unwrap();
        assert_eq!(log.take(true), ALL);
        let data = document! { "title": "c", "_status": "draft" };
        cms.update_by_id(update(&id, data)).await.unwrap();
        assert_eq!(log.take(false), ALL);
        let data = document! { "title": "d", "_status": "published" };
        cms.update_by_id(update(&id, data).draft(true))
            .await
            .unwrap();
        assert_eq!(log.take(false), ALL);

        let first = versions(&cms).await[0].id().unwrap();
        for draft in [true, false] {
            let restore = RestoreVersion::new("posts", first.clone()).draft(draft);
            cms.restore_version(restore.override_access(true))
                .await
                .unwrap();
            assert_eq!(log.take(draft), ALL);
        }

        let mut args = Validate::new("posts").draft(true).override_access(true);
        args.id = Some(id);
        args.data = Some(titled("e"));
        assert!(cms.validate(args).await.unwrap().valid);
        assert_eq!(log.take(false), BEFORE);
    });
}

#[test]
fn hooks_of_a_global_know_if_a_draft_is_saved() {
    run(async {
        let log = Log::default();
        let [validate, change, after] = ["validate", "change", "after"].map(|stage| log.add(stage));
        let menu = Global::new("menu")
            .field(logged_title(&log))
            .versions(GlobalVersions::new().drafts(true))
            .before_validate(move |args: GlobalBeforeValidateArgs| validate(args.draft))
            .before_change(move |args: GlobalBeforeValidateArgs| change(args.draft))
            .after_change(move |args: GlobalAfterChangeArgs| after(args.draft));
        let cms = cms(posts(CollectionVersions::new()), menu).await;

        let data = document! { "title": "a", "_status": "published" };
        cms.update_global(update_menu(data)).await.unwrap();
        assert_eq!(log.take(false), ALL);
        cms.update_global(update_menu(titled("b")).draft(true))
            .await
            .unwrap();
        assert_eq!(log.take(true), ALL);
        let data = document! { "title": "c", "_status": "draft" };
        cms.update_global(update_menu(data)).await.unwrap();
        assert_eq!(log.take(false), ALL);

        let first = menu_versions(&cms).await[0].id().unwrap();
        for draft in [true, false] {
            let restore = RestoreGlobalVersion::new("menu", first.clone()).draft(draft);
            cms.restore_global_version(restore.override_access(true))
                .await
                .unwrap();
            assert_eq!(log.take(draft), ["field after", "after"]);
        }

        let mut args = ValidateGlobal::new("menu")
            .draft(true)
            .override_access(true);
        args.data = Some(titled("d"));
        assert!(cms.validate_global(args).await.unwrap().valid);
        assert_eq!(log.take(false), BEFORE);
    });
}

#[test]
fn a_global_that_may_not_be_read_has_no_status() {
    run(async {
        let menu = menu(GlobalVersions::new().drafts(true))
            .read_access(|_: AccessArgs| Access::Where(field("_status").equals("published")));
        let cms = cms(posts(CollectionVersions::new()), menu).await;
        let data = document! { "title": "a", "_status": "draft" };
        cms.update_global(update_menu(data).draft(true))
            .await
            .unwrap();
        let found = cms.find_global(FindGlobal::new("menu")).await.unwrap();
        assert_eq!(found, Some(Document::new()));
    });
}

#[test]
fn a_new_document_gets_a_slug_that_no_stored_document_has() {
    run(async {
        let versions = CollectionVersions::new().drafts(true);
        let posts = posts(versions).field(slug("slug"));
        let cms = cms(posts, menu(GlobalVersions::new())).await;
        let draft = || {
            let create = Create::new("posts", Document::new()).draft(true);
            cms.create(create.override_access(true))
        };
        let first = draft().await.unwrap();
        let renamed = update(&first.id().unwrap(), document! { "slug": "renamed" });
        cms.update_by_id(renamed.draft(true)).await.unwrap();
        let second = draft().await.unwrap();
        assert_eq!(first["slug"], "post-1");
        assert_eq!(second["slug"], "post-2");
    });
}
