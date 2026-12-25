mod common;

use cargohold::{
    Cms, Collection, CollectionVersions, Config, Create, Document, Drafts, LocalApi, Locale,
    Localization, Memory, Toggle, Update, UpdateById, Value, db, db::DbContext, document, field,
    json, select, start, text,
};
use common::{cms, create, run};

fn posts(drafts: bool, max_per_doc: i64) -> Collection {
    let versions = CollectionVersions::new().max_per_doc(max_per_doc);
    let posts = Collection::new("posts").field(text("title"));
    if drafts {
        let versions = versions.drafts(Drafts::new());
        posts.field(text("_status")).versions(versions)
    } else {
        posts.versions(versions)
    }
}

async fn stored(cms: &Cms) -> Document {
    let args = db::FindOne::new("posts");
    let doc = cms.db.find_one(&DbContext::default(), args).await;
    doc.unwrap().unwrap()
}

async fn versions(cms: &Cms) -> Vec<Document> {
    let args = db::Find::new("posts").sort("id").pagination(false);
    let page = cms.db.find_versions(&DbContext::default(), args).await;
    page.unwrap().docs
}

async fn titles(cms: &Cms) -> Vec<String> {
    let title = |version: &Document| version["version"]["title"].as_str().unwrap().into();
    versions(cms).await.iter().map(title).collect()
}

fn update(title: &str) -> UpdateById {
    UpdateById::new("posts", 1, document! { "title": title }).override_access(true)
}

async fn pause() {
    tokio::time::sleep(std::time::Duration::from_millis(2)).await;
}

#[test]
fn each_write_saves_a_version() {
    run(async {
        let cms = cms([posts(false, 2)]).await;
        create(&cms, "posts", document! { "title": "a" }).await;
        for title in ["b", "c"] {
            pause().await;
            let updated = cms.update_by_id(update(title)).await.unwrap();
            assert_eq!(updated["id"], 1);
        }
        assert_eq!(titles(&cms).await, ["b", "c"]);
        let versions = versions(&cms).await;
        assert_ne!(versions[0].get("latest"), Some(&true.into()));
        assert_eq!(versions[1]["latest"], true);
        assert_eq!(versions[1]["parent"], 1);
        assert_eq!(stored(&cms).await["title"], "c");
    });
}

#[test]
fn a_draft_leaves_the_published_document_alone() {
    run(async {
        let cms = cms([posts(true, 100)]).await;
        let data = document! { "title": "a", "_status": "published" };
        create(&cms, "posts", data).await;
        pause().await;
        let draft = cms.update_by_id(update("b").draft(true)).await.unwrap();
        assert_eq!(draft["title"], "b");
        assert_eq!(draft["_status"], "draft");
        assert_eq!(draft["id"], 1);
        assert_eq!(stored(&cms).await["title"], "a");

        pause().await;
        let publish = document! { "title": "b", "_status": "published" };
        let args = UpdateById::new("posts", 1, publish)
            .override_access(true)
            .draft(true);
        assert_eq!(cms.update_by_id(args).await.unwrap()["title"], "b");
        assert_eq!(stored(&cms).await["title"], "b");
        assert_eq!(titles(&cms).await, ["a", "b", "b"]);
    });
}

#[test]
fn many_drafts_are_found_by_their_latest_version() {
    run(async {
        let cms = cms([posts(true, 100)]).await;
        create(&cms, "posts", document! { "title": "a" }).await;
        pause().await;
        cms.update_by_id(update("b").draft(true)).await.unwrap();
        pause().await;
        let change = |title: &str, draft: bool| {
            Update::new("posts", document! { "title": "c" })
                .override_access(true)
                .draft(draft)
                .filter(field("title").equals(title).and(field("id").equals(1)))
        };
        assert!(
            cms.update(change("b", false))
                .await
                .unwrap()
                .docs
                .is_empty()
        );
        let updated = cms.update(change("b", true)).await.unwrap();
        assert_eq!(updated.docs[0]["title"], "c");
        assert_eq!(stored(&cms).await["title"], "a");
    });
}

#[test]
fn autosave_and_unpublish_reuse_the_latest_version() {
    run(async {
        let cms = cms([posts(true, 100)]).await;
        let args = Create::new("posts", document! { "title": "a" })
            .override_access(true)
            .draft(true);
        assert_eq!(cms.create(args).await.unwrap()["_status"], "draft");
        for title in ["b", "c"] {
            pause().await;
            let args = update(title).draft(true).autosave(true);
            cms.update_by_id(args).await.unwrap();
        }
        assert_eq!(titles(&cms).await, ["a", "c"]);
        pause().await;
        let args = update("d").unpublish_all_locales(true);
        cms.update_by_id(args).await.unwrap();
        assert_eq!(titles(&cms).await, ["a", "d"]);
        assert_eq!(stored(&cms).await["title"], "d");
    });
}

#[test]
fn collections_without_versions_ignore_drafts() {
    run(async {
        let posts = Collection::new("posts")
            .field(text("title"))
            .versions(Toggle::Disabled);
        let cms = cms([posts]).await;
        create(&cms, "posts", document! { "title": "a" }).await;
        cms.update_by_id(update("b").draft(true)).await.unwrap();
        assert_eq!(stored(&cms).await["title"], "b");
        assert!(versions(&cms).await.is_empty());
    });
}

#[test]
fn each_language_has_its_own_status() {
    run(async {
        let status = select("_status", ["draft", "published"]).localized();
        let versions = CollectionVersions::new().drafts(Drafts::new().localize_status(true));
        let posts = Collection::new("posts")
            .field(text("title").localized())
            .field(text("code"))
            .field(status)
            .versions(versions);
        let locales = ["en", "de"].map(Into::into).to_vec();
        let config = Config::new("secret", Memory)
            .localization(Localization::new(locales, "en"))
            .collection(posts);
        let cms = start(config).await.unwrap();
        let newest = async || versions_status(&cms).await;
        let german = |data: Document| {
            let update = UpdateById::new("posts", 1, data).override_access(true);
            update.locale(Locale::Code("de".into()))
        };

        let data = document! { "title": "one", "_status": "published" };
        create(&cms, "posts", data).await;
        assert_eq!(newest().await, json!({ "en": "published" }));

        let draft = german(document! { "title": "eins" }).draft(true);
        cms.update_by_id(draft).await.unwrap();
        assert_eq!(newest().await, json!({ "en": "published", "de": "draft" }));
        assert_eq!(stored(&cms).await["title"], json!({ "en": "one" }));

        let publish = german(document! { "_status": "published" });
        cms.update_by_id(publish).await.unwrap();
        let doc = stored(&cms).await;
        assert_eq!(doc["title"], json!({ "en": "one", "de": "eins" }));
        assert_eq!(
            doc["_status"],
            json!({ "en": "published", "de": "published" })
        );

        let shared = german(document! { "code": "x" }).draft(true);
        cms.update_by_id(shared).await.unwrap();
        assert_eq!(newest().await, json!({ "en": "draft", "de": "draft" }));
        assert_eq!(
            stored(&cms).await.get("code").cloned().unwrap_or_default(),
            Value::Null
        );

        let publish = german(document! {}).publish_all_locales(true);
        cms.update_by_id(publish).await.unwrap();
        let all = json!({ "en": "published", "de": "published" });
        assert_eq!(stored(&cms).await["_status"], all);
        assert_eq!(newest().await, all);

        let unpublish = german(document! {}).unpublish_all_locales(true);
        cms.update_by_id(unpublish).await.unwrap();
        let none = json!({ "en": "draft", "de": "draft" });
        assert_eq!(stored(&cms).await["_status"], none);
        assert_eq!(newest().await, none);
    });
}

async fn versions_status(cms: &Cms) -> Value {
    versions(cms).await.last().unwrap()["version"]["_status"].clone()
}
