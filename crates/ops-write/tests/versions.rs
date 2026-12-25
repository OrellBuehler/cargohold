mod common;

use cargohold::{
    Cms, Collection, CollectionVersions, Create, Document, Drafts, LocalApi, Toggle, Update,
    UpdateById, db, db::DbContext, document, field, text,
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
