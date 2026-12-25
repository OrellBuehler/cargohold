use std::time::Duration;

use cargohold::{
    Access, AccessArgs, Cms, Config, CountGlobalVersions, Document, DocumentExt, Drafts,
    FindGlobal, FindGlobalVersionById, FindGlobalVersions, Global, GlobalReadHookArgs,
    GlobalVersions, Id, LocalApi, Memory, RequestOptions, RestoreGlobalVersion, UpdateGlobal, User,
    Value, document, field, start, text,
};

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

async fn cms(global: Global) -> Cms {
    let config = Config::new("secret", Memory).global(global);
    start(config).await.unwrap()
}

fn menu() -> Global {
    Global::new("menu")
        .field(text("title"))
        .versions(GlobalVersions::new().drafts(Drafts::new()))
}

async fn update(cms: &Cms, data: Document) {
    tokio::time::sleep(Duration::from_millis(2)).await;
    let args = UpdateGlobal::new("menu", data).override_access(true);
    cms.update_global(args).await.unwrap();
}

async fn versions(cms: &Cms) -> Vec<Document> {
    let args = FindGlobalVersions::new("menu").override_access(true);
    let page = cms.find_global_versions(args.sort("id")).await;
    page.unwrap().docs
}

async fn stored(cms: &Cms) -> Document {
    let args = FindGlobal::new("menu").override_access(true);
    cms.find_global(args).await.unwrap().unwrap()
}

fn titles(versions: &[Document]) -> Vec<&str> {
    let title = |version| Document::at(version, "version.title")?.as_str();
    versions.iter().filter_map(title).collect()
}

fn reader() -> RequestOptions {
    RequestOptions {
        user: Some(Some(User::new("users", document! { "id": 1 }))),
        ..RequestOptions::default()
    }
}

#[test]
fn versions_follow_the_rule_for_reading() {
    run(async {
        let global = menu().read_access(|args: AccessArgs| match args.user() {
            Some(_) => Access::Where(field("title").equals("open")),
            None => false.into(),
        });
        let cms = cms(global).await;
        for title in ["open", "closed"] {
            update(&cms, document! { "title": title }).await;
        }
        let all = versions(&cms).await;
        assert_eq!(titles(&all), ["open", "closed"]);
        assert_eq!(all[0].at("version.globalType"), Some(&"menu".into()));

        let find = |request| FindGlobalVersions::new("menu").request(request);
        let visible = cms.find_global_versions(find(reader())).await.unwrap();
        assert_eq!(titles(&visible.docs), ["open"]);
        let refused = cms.find_global_versions(find(RequestOptions::default()));
        assert!(refused.await.unwrap_err().is("Forbidden"));

        let count = |request| CountGlobalVersions::new("menu").request(request);
        let total = cms.count_global_versions(count(reader())).await.unwrap();
        assert_eq!(total.total_docs, 1);
        let quiet = count(RequestOptions::default()).disable_errors(true);
        assert_eq!(
            cms.count_global_versions(quiet).await.unwrap().total_docs,
            0
        );

        let one = |index: usize| {
            let id = all[index].id().unwrap();
            FindGlobalVersionById::new("menu", id).request(reader())
        };
        let found = cms.find_global_version_by_id(one(0)).await.unwrap();
        assert_eq!(titles(&[found.unwrap()]), ["open"]);
        let refused = cms.find_global_version_by_id(one(1)).await;
        assert!(refused.unwrap_err().is("Forbidden"));
        let quiet = one(1).disable_errors(true);
        assert_eq!(cms.find_global_version_by_id(quiet).await.unwrap(), None);
        for id in [Id::from(99), "".into()] {
            let missing = FindGlobalVersionById::new("menu", id).override_access(true);
            let missing = cms.find_global_version_by_id(missing).await;
            assert!(missing.unwrap_err().is("NotFound"));
        }
    });
}

#[test]
fn a_global_without_versions_has_none() {
    run(async {
        let cms = cms(menu().versions(false)).await;
        let find = FindGlobalVersions::new("menu").override_access(true);
        assert!(
            cms.find_global_versions(find)
                .await
                .unwrap_err()
                .is("NotFound")
        );
        let one = || FindGlobalVersionById::new("menu", 1).override_access(true);
        let missing = cms.find_global_version_by_id(one()).await;
        assert!(missing.unwrap_err().is("NotFound"));
        let quiet = cms.find_global_version_by_id(one().disable_errors(true));
        assert_eq!(quiet.await.unwrap(), None);
    });
}

#[test]
fn hooks_see_the_content_of_the_version() {
    run(async {
        let global = menu()
            .before_read(|mut args: GlobalReadHookArgs| {
                args.doc.insert("before".into(), true.into());
                Some(args.doc)
            })
            .after_read(|mut args: GlobalReadHookArgs| {
                let has_query = args.query.is_some();
                let seen = format!("{} {has_query}", args.find_many);
                args.doc.insert("after".into(), seen.into());
                Some(args.doc)
            });
        let cms = cms(global).await;
        update(&cms, document! { "title": "a" }).await;
        let all = versions(&cms).await;
        assert_eq!(all[0].at("version.after"), Some(&"true true".into()));
        assert_eq!(all[0].at("version.before"), None);
        let one = FindGlobalVersionById::new("menu", all[0].id().unwrap()).override_access(true);
        let found = cms.find_global_version_by_id(one).await.unwrap().unwrap();
        assert_eq!(found["id"], all[0]["id"]);
        assert_eq!(found.at("version.before"), Some(&true.into()));
        assert_eq!(found.at("version.after"), Some(&"false true".into()));
    });
}

#[test]
fn a_version_is_restored_as_it_is_or_as_a_draft() {
    run(async {
        let cms = cms(menu()).await;
        for title in ["a", "b"] {
            update(&cms, document! { "title": title, "_status": "published" }).await;
        }
        let first = versions(&cms).await[0].id().unwrap();
        let restore = || RestoreGlobalVersion::new("menu", first.clone()).override_access(true);
        tokio::time::sleep(Duration::from_millis(2)).await;

        let doc = cms
            .restore_global_version(restore().draft(true))
            .await
            .unwrap();
        assert_eq!(
            (&doc["title"], &doc["_status"]),
            (&Value::from("a"), &Value::from("draft"))
        );
        assert_eq!(doc["globalType"], "menu");
        assert_eq!(stored(&cms).await["title"], "b");

        tokio::time::sleep(Duration::from_millis(2)).await;
        let doc = cms.restore_global_version(restore()).await.unwrap();
        assert_eq!(doc["_status"], "published");
        assert_eq!(stored(&cms).await["title"], "a");
        assert_eq!(titles(&versions(&cms).await), ["a", "b", "a", "a"]);

        let missing = RestoreGlobalVersion::new("menu", 99).override_access(true);
        let missing = cms.restore_global_version(missing).await;
        assert!(missing.unwrap_err().is("NotFound"));
    });
}

#[test]
fn restoring_follows_the_rules_for_versions_and_updates() {
    run(async {
        let global = menu()
            .read_versions_access(|_: AccessArgs| Access::Where(field("version.title").equals("a")))
            .update_access(|args: AccessArgs| {
                let is_draft = args.data.is_some_and(|data| data["_status"] == "draft");
                match is_draft {
                    true => true.into(),
                    false => Access::Where(field("title").equals("none")),
                }
            });
        let cms = cms(global).await;
        for title in ["a", "b"] {
            update(&cms, document! { "title": title, "_status": "published" }).await;
        }
        let all = versions(&cms).await;
        let restore = |index: usize| {
            RestoreGlobalVersion::new("menu", all[index].id().unwrap()).request(reader())
        };
        let refused = cms.restore_global_version(restore(1).draft(true)).await;
        assert!(refused.unwrap_err().is("Forbidden"));
        let refused = cms.restore_global_version(restore(0)).await;
        assert!(refused.unwrap_err().is("Forbidden"));
        let restored = cms.restore_global_version(restore(0).draft(true)).await;
        assert_eq!(restored.unwrap()["title"], "a");
    });
}
