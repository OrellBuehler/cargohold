mod common;

use cargohold::{
    AfterChangeArgs, BeforeChangeArgs, Cms, Collection, CollectionVersions, Config, Drafts,
    Duplicate, FieldAccessArgs, LocalApi, Locale, Localization, Memory, Operation, UpdateById,
    Value, array, document, field, group, json, start, text,
};
use common::{cms, create, run};

fn duplicate(id: i64) -> Duplicate {
    Duplicate::new("posts", id)
}

#[test]
fn a_copy_keeps_the_values_and_gets_its_own_id() {
    run(async {
        let posts = Collection::new("posts")
            .field(text("title"))
            .field(text("slug").disable_duplicate())
            .field(array("rows").field(text("name")))
            .field(group("seo").field(text("robots")))
            .before_change(|args: BeforeChangeArgs| {
                assert_eq!(args.operation, Operation::Create);
                let mut data = args.data;
                let original = args.original_doc.unwrap();
                data.insert(
                    "from".into(),
                    original.get("title").cloned().unwrap_or_default(),
                );
                data
            })
            .field(text("from"))
            .after_change(|args: AfterChangeArgs| {
                assert!(args.previous_doc.unwrap().is_empty());
            });
        let cms = cms([posts]).await;
        let data = document! {
            "title": "one",
            "slug": "one",
            "rows": [{ "name": "a" }, { "name": "b" }],
            "seo": { "robots": "none" },
        };
        let source = create(&cms, "posts", data).await;
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;

        let args = duplicate(1)
            .override_access(true)
            .data(document! { "title": "two" });
        let copy = cms.duplicate(args).await.unwrap();
        assert_eq!(copy["id"], 2);
        assert_eq!(copy["title"], "two");
        assert_eq!(copy["from"], "one");
        assert_eq!(copy.get("slug").cloned().unwrap_or_default(), Value::Null);
        assert_eq!(copy["seo"], json!({ "robots": "none" }));
        assert_eq!(copy["rows"][1]["name"], "b");
        assert!(copy["createdAt"].as_str() > source["createdAt"].as_str());
    });
}

#[test]
fn a_copy_needs_permission_to_read_the_source() {
    run(async {
        let posts = Collection::new("posts")
            .field(text("title"))
            .field(text("owner"))
            .field(text("secret").read_access(|_: FieldAccessArgs| false))
            .field(
                array("rows")
                    .field(text("name"))
                    .field(text("secret").read_access(|_: FieldAccessArgs| false)),
            )
            .create_access(|_| true)
            .read_access(|_| field("owner").equals("me"));
        let locked = Collection::new("locked").disable_duplicate(true);
        let cms = cms([posts, locked]).await;
        for owner in ["me", "you"] {
            let data = document! {
                "owner": owner,
                "secret": "x",
                "rows": [{ "name": "a", "secret": "y" }],
            };
            create(&cms, "posts", data).await;
        }

        let error = cms.duplicate(duplicate(2)).await.unwrap_err();
        assert!(error.is("Forbidden"));
        let missing = duplicate(9).override_access(true);
        let error = cms.duplicate(missing).await.unwrap_err();
        assert!(error.is("NotFound"));
        let args = Duplicate::new("locked", 1).override_access(true);
        let error = cms.duplicate(args).await.unwrap_err();
        assert_eq!(
            error.message,
            "The collection with slug locked cannot be duplicated."
        );

        cms.duplicate(duplicate(1)).await.unwrap();
        let copy = by_id(&cms, 3).await;
        assert_eq!(copy["owner"], "me");
        assert_eq!(copy.get("secret").cloned().unwrap_or_default(), Value::Null);
        let row = copy["rows"][0].as_object().unwrap();
        assert_eq!(row["name"], "a");
        assert_eq!(row.get("secret").cloned().unwrap_or_default(), Value::Null);
    });
}

async fn by_id(cms: &Cms, id: i64) -> cargohold::Document {
    let args = cargohold::db::FindOne {
        filter: field("id").equals(id),
        ..cargohold::db::FindOne::new("posts")
    };
    let doc = cms.db.find_one(&Default::default(), args).await;
    doc.unwrap().unwrap()
}

#[test]
fn a_copy_starts_from_the_newest_draft() {
    run(async {
        let posts = Collection::new("posts")
            .field(text("title"))
            .versions(CollectionVersions::new().drafts(Drafts::new()));
        let cms = cms([posts]).await;
        let data = document! { "title": "old", "_status": "published" };
        create(&cms, "posts", data).await;
        let draft = UpdateById::new("posts", 1, document! { "title": "new" });
        let draft = draft.draft(true).override_access(true);
        cms.update_by_id(draft).await.unwrap();

        let args = duplicate(1).draft(true).override_access(true);
        let copy = cms.duplicate(args).await.unwrap();
        assert_eq!(copy["title"], "new");
        assert_eq!(copy["_status"], "draft");
    });
}

#[test]
fn a_copy_stays_published_in_other_locales() {
    run(async {
        let drafts = || CollectionVersions::new().drafts(Drafts::new());
        let posts = Collection::new("posts").field(text("title").localized());
        let pages = Collection::new("pages").field(text("title"));
        let locales = ["en", "de"].map(Into::into).to_vec();
        let config = Config::new("secret", Memory)
            .localization(Localization::new(locales, "en"))
            .collection(posts.versions(drafts()))
            .collection(pages.versions(drafts()));
        let cms = start(config).await.unwrap();
        for (collection, published, copied) in [
            (
                "posts",
                json!({ "en": "published", "de": "published" }),
                json!({ "en": "published", "de": "draft" }),
            ),
            ("pages", json!("published"), json!("draft")),
        ] {
            let data = document! { "title": "a", "_status": "published" };
            create(&cms, collection, data.clone()).await;
            let args = UpdateById::new(collection, 1, data)
                .override_access(true)
                .locale(Locale::Code("de".into()));
            cms.update_by_id(args).await.unwrap();
            let args = || Duplicate::new(collection, 1).override_access(true);
            let copy = cms.duplicate(args()).await.unwrap();
            assert_eq!(copy["_status"], "published");
            let args = args().draft(true).locale(Locale::Code("de".into()));
            let copy = cms.duplicate(args).await.unwrap();
            assert_eq!(copy["_status"], "draft");
            for (id, status) in [(1, &published), (2, &published), (3, &copied)] {
                let args = cargohold::db::FindOne {
                    filter: field("id").equals(id),
                    ..cargohold::db::FindOne::new(collection)
                };
                let doc = cms.db.find_one(&Default::default(), args).await;
                assert_eq!(doc.unwrap().unwrap()["_status"], *status);
            }
        }
    });
}

#[test]
fn a_copy_can_take_some_locales() {
    run(async {
        let posts = Collection::new("posts")
            .field(text("title").localized())
            .field(text("code"))
            .field(group("seo").field(text("name").localized()))
            .field(
                array("rows")
                    .localized()
                    .field(text("name"))
                    .field(group("deep").field(text("name").localized())),
            );
        let locales = ["en", "de", "fr"].map(Into::into).to_vec();
        let config = Config::new("secret", Memory)
            .localization(Localization::new(locales, "en"))
            .collection(posts);
        let cms = start(config).await.unwrap();
        create(&cms, "posts", document! { "title": "a" }).await;
        for locale in ["en", "de", "fr"] {
            let data = document! {
                "title": locale,
                "code": "x",
                "seo": { "name": locale },
                "rows": [{ "name": locale, "deep": { "name": locale } }],
            };
            let args = UpdateById::new("posts", 1, data)
                .override_access(true)
                .locale(Locale::Code(locale.into()));
            cms.update_by_id(args).await.unwrap();
        }

        let args = duplicate(1)
            .override_access(true)
            .selected_locales(vec!["en".into(), "de".into()]);
        cms.duplicate(args).await.unwrap();
        let copy = by_id(&cms, 2).await;
        assert_eq!(copy["title"], json!({ "en": "en", "de": "de" }));
        assert_eq!(copy["code"], "x");
        assert_eq!(copy["seo"], json!({ "name": { "en": "en", "de": "de" } }));
        let rows = copy["rows"].as_object().unwrap();
        assert_eq!(rows.keys().collect::<Vec<_>>(), ["en", "de"]);
        assert_eq!(rows["de"][0]["deep"], json!({ "name": "de" }));
    });
}
