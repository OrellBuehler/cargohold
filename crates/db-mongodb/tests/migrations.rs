mod common;

use cargohold::{
    Block, Collection, CollectionVersions, Config, Drafts, Error, Global, GlobalVersions,
    ImageSize, Localization, Req, Upload, array, blocks,
    db::{CreateMigration, DbContext, FindOne, Migrate, Migration, PredefinedMigration},
    document, json, migrate, migrate_down, relationship, sanitize, text,
};
use cargohold_db_mongodb::MongoDb;
use common::{indexes, insert, start, stored, with_database};
use mongodb::{
    Database, IndexModel,
    bson::{Bson, Document, doc, oid::ObjectId},
    options::IndexOptions,
};

fn calls(up: PredefinedMigration, down: Option<PredefinedMigration>) -> Vec<Migration> {
    let run = |migration: Option<PredefinedMigration>| {
        move |req: Req| {
            let migration = migration.clone();
            async move {
                match migration {
                    Some(migration) => req.predefined_migration(migration).await,
                    None => Ok(()),
                }
            }
        }
    };
    vec![Migration::new("predefined", run(Some(up)), run(down))]
}

fn localization() -> Localization {
    Localization::new(["en".into(), "de".into()], "en")
}

async fn migrated(config: Config) -> Result<(), Error> {
    let cms = start(config).await;
    migrate(&cms, Migrate::default()).await.map(|_| ())
}

#[tokio::test]
async fn writes_migration_files() {
    let directory = std::env::temp_dir().join(format!("mongodb-migrations-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let create = async |file: Option<&str>, migration_name: Option<&str>, skip_empty| {
        let db = cargohold_db_mongodb::mongodb("mongodb://localhost").migration_dir(&directory);
        let (config, db) = sanitize(Config::new("secret", db)).await.unwrap();
        let args = CreateMigration {
            file: file.map(Into::into),
            migration_name: migration_name.map(Into::into),
            skip_empty,
            ..CreateMigration::default()
        };
        let created = db.create_migration(config.into(), args).await?;
        let source = created
            .path
            .map(|path| std::fs::read_to_string(path).unwrap());
        Ok::<_, Error>(source)
    };
    for (name, up, down) in [
        ("localize-status", "LocalizeStatus", None),
        ("relationships-v2-v3", "RelationshipsV2V3", None),
        (
            "sizes-to-variants",
            "SizesToVariants",
            Some("VariantsToSizes"),
        ),
        ("versions-v1-v2", "VersionsV1V2", None),
    ] {
        let file = format!("@payloadcms/db-mongodb/{name}");
        let source = create(Some(&file), None, false).await.unwrap().unwrap();
        let calls = source.matches("PredefinedMigration::").count();
        assert_eq!(calls, 1 + usize::from(down.is_some()), "{source}");
        for call in [Some(up), down].into_iter().flatten() {
            assert!(
                source.contains(&format!("PredefinedMigration::{call}")),
                "{source}"
            );
        }
    }
    let blank = create(None, Some("rename posts"), false)
        .await
        .unwrap()
        .unwrap();
    assert!(!blank.contains("PredefinedMigration"), "{blank}");
    assert!(create(None, None, true).await.unwrap().is_none());
    let error = create(Some("@payloadcms/db-mongodb/other"), None, false)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("other"), "{error}");
    std::fs::remove_dir_all(&directory).unwrap();
}

fn media(db: MongoDb) -> Config {
    Config::new("secret", db).collection(
        Collection::new("media")
            .versions(true)
            .field(text("alt"))
            .upload(Upload::default().variants([ImageSize::new("card")])),
    )
}

async fn index(database: &Database, collection: &str, keys: Document, options: IndexOptions) {
    let index = IndexModel::builder().keys(keys).options(options).build();
    let collection = database.collection::<Document>(collection);
    collection.create_index(index).await.unwrap();
}

#[tokio::test]
async fn sizes_become_variants_and_back() {
    with_database("sizes", async |db, database| {
        let sizes = doc! { "card": { "filename": "b.png", "width": 10 } };
        let old = [
            doc! { "filename": "a.png", "sizes": sizes.clone() },
            doc! { "filename": "c.png" },
        ];
        insert(&database, "media", old.to_vec()).await;
        let version = doc! { "version": { "filename": "a.png", "sizes": sizes.clone() } };
        insert(&database, "_media_versions", vec![version]).await;
        let plain = IndexOptions::default();
        index(&database, "media", doc! { "sizes.card.filename": 1 }, plain).await;
        let own = IndexOptions::builder()
            .partial_filter_expression(doc! { "sizes.card.width": { "$gt": 5 } })
            .build();
        index(
            &database,
            "media",
            doc! { "alt": 1, "sizes.card.width": -1 },
            own,
        )
        .await;
        let texts = IndexOptions::builder()
            .weights(doc! { "sizes.card.url": 3 })
            .build();
        index(&database, "media", doc! { "sizes.card.url": "text" }, texts).await;

        let up = PredefinedMigration::SizesToVariants;
        let down = PredefinedMigration::VariantsToSizes;
        let config = || media(db.clone().migrations(calls(up.clone(), Some(down.clone()))));
        let cms = start(config()).await;
        migrate(&cms, Migrate::default()).await.unwrap();
        let documents = stored(&database, "media").await;
        assert_eq!(documents[0].get_document("variants").unwrap(), &sizes);
        assert!(
            documents
                .iter()
                .all(|document| !document.contains_key("sizes"))
        );
        assert!(!documents[1].contains_key("variants"));
        let versions = stored(&database, "_media_versions").await;
        let version = versions[0].get_document("version").unwrap();
        assert_eq!(version.get_document("variants").unwrap(), &sizes);
        let names = indexes(&database, "media").await;
        assert!(
            names.iter().all(|name| !name.contains("sizes")),
            "{names:?}"
        );
        for name in [
            "variants.card.filename_1",
            "alt_1_variants.card.width_-1",
            "variants.card.url_text",
        ] {
            assert!(names.iter().any(|it| it == name), "{name}: {names:?}");
        }

        migrate_down(&cms).await.unwrap();
        let documents = stored(&database, "media").await;
        assert_eq!(documents[0].get_document("sizes").unwrap(), &sizes);
        let names = indexes(&database, "media").await;
        assert!(
            names.iter().all(|name| !name.contains("variants")),
            "{names:?}"
        );

        let other = doc! { "variants": { "large": { "filename": "d.png" } } };
        insert(&database, "media", vec![other]).await;
        let error = migrate(&cms, Migrate::default()).await.unwrap_err();
        assert!(
            error
                .to_string()
                .contains("both \"sizes\" and \"variants\" data"),
            "{error}"
        );
        let documents = stored(&database, "media").await;
        assert_eq!(documents[0].get_document("sizes").unwrap(), &sizes);
    })
    .await;
}

fn drafts(db: MongoDb) -> Config {
    let per_language = || Drafts::default().localize_status(true);
    let versions = CollectionVersions::default().drafts(per_language());
    Config::new("secret", db)
        .localization(localization())
        .collection(
            Collection::new("posts")
                .versions(versions)
                .field(text("title").localized()),
        )
        .collection(Collection::new("tags").field(text("title").localized()))
        .global(
            Global::new("site")
                .versions(GlobalVersions::default().drafts(per_language()))
                .field(text("title").localized()),
        )
        .global(
            Global::new("menu")
                .versions(GlobalVersions::default().drafts(per_language()))
                .field(text("title").localized()),
        )
}

#[tokio::test]
async fn status_becomes_one_per_language() {
    with_database("status", async |db, database| {
        let [post, without_versions, changed, only_english, unpublished] =
            [(); 5].map(|()| ObjectId::new());
        let mut posts = [post, without_versions, changed, only_english, unpublished]
            .map(|id| doc! { "_id": id, "_status": "published" });
        posts[4].insert("_status", "draft");
        insert(&database, "posts", posts.to_vec()).await;
        let day = |day: i64| mongodb::bson::DateTime::from_millis(day * 86_400_000);
        let version = |at: i64, status: &str, more: Document| {
            let mut version = doc! {
                "parent": post, "createdAt": day(at), "version": { "_status": status },
            };
            version.extend(more);
            version
        };
        let of = |id: ObjectId| doc! { "parent": id };
        let versions = vec![
            version(1, "published", doc! {}),
            version(2, "draft", doc! {}),
            version(3, "published", doc! { "publishedLocale": "en" }),
            version(4, "draft", doc! { "snapshot": true }),
            version(
                5,
                "published",
                doc! { "publishedLocale": "de", "snapshot": false },
            ),
            version(1, "published", of(changed)),
            version(2, "draft", of(changed)),
            version(
                1,
                "published",
                doc! { "parent": only_english, "publishedLocale": "en" },
            ),
            version(2, "draft", of(only_english)),
            version(1, "published", of(unpublished)),
            version(2, "draft", of(unpublished)),
        ];
        insert(&database, "_posts_versions", versions).await;
        let globals =
            ["site", "menu"].map(|slug| doc! { "globalType": slug, "_status": "published" });
        insert(&database, "globals", globals.to_vec()).await;
        let version = doc! { "createdAt": day(1), "version": { "_status": "draft" } };
        insert(&database, "_site_versions", vec![version]).await;

        let migrations = calls(PredefinedMigration::LocalizeStatus, None);
        migrated(drafts(db.clone().migrations(migrations)))
            .await
            .unwrap();
        let versions = stored(&database, "_posts_versions").await;
        let statuses: Vec<_> = versions
            .iter()
            .map(|version| {
                version
                    .get_document("version")
                    .unwrap()
                    .get("_status")
                    .unwrap()
            })
            .map(|status| json!(status))
            .collect();
        let both = |en: &str, de: &str| json!({ "en": en, "de": de });
        assert_eq!(
            statuses,
            [
                both("published", "published"),
                both("draft", "draft"),
                both("published", "draft"),
                both("published", "published"),
                both("published", "published"),
                both("draft", "draft"),
                both("published", "draft"),
                both("draft", "draft"),
                both("published", "published"),
                both("draft", "draft"),
            ]
        );
        assert!(
            versions
                .iter()
                .all(|version| !version.contains_key("snapshot"))
        );
        let posts = stored(&database, "posts").await;
        let statuses = posts.iter().map(|post| json!(post.get("_status").unwrap()));
        assert_eq!(
            statuses.collect::<Vec<_>>(),
            [
                both("published", "published"),
                both("published", "published"),
                both("published", "published"),
                both("published", "draft"),
                both("draft", "draft"),
            ]
        );
        let globals = stored(&database, "globals").await;
        let statuses = globals.iter().map(|it| json!(it.get("_status").unwrap()));
        assert_eq!(
            statuses.collect::<Vec<_>>(),
            [
                both("published", "published"),
                both("published", "published")
            ]
        );

        let cms = start(drafts(db)).await;
        let ctx = DbContext::default();
        let again = PredefinedMigration::LocalizeStatus;
        cms.db.predefined_migration(&ctx, again).await.unwrap();
        assert_eq!(stored(&database, "_posts_versions").await, versions);
    })
    .await;
}

fn pages(db: MongoDb) -> Config {
    let who = || relationship("who", "people");
    let person = Block::new("person").field(who());
    Config::new("secret", db)
        .localization(localization())
        .collection(
            Collection::new("people")
                .versions(false)
                .field(text("name")),
        )
        .collection(
            Collection::new("pages")
                .versions(true)
                .field(relationship("owner", "people"))
                .field(relationship("friends", "people").has_many(true).localized())
                .field(relationship("any", ["people", "pages"]))
                .field(array("items").field(who()))
                .field(blocks("layout").block(person)),
        )
        .global(Global::new("site").versions(false).field(who()))
}

#[tokio::test]
async fn text_ids_become_object_ids() {
    with_database("relations", async |db, database| {
        let id = ObjectId::new();
        let page = |id: Bson| {
            doc! {
                "owner": id.clone(),
                "friends": { "en": [id.clone()], "de": [] },
                "any": { "relationTo": "people", "value": id.clone() },
                "items": [{ "who": id.clone(), "id": "a" }],
                "layout": [{ "blockType": "person", "who": id, "id": "b" }],
            }
        };
        let without_id = |mut document: Document| {
            document.remove("_id");
            document
        };
        let pages_before = (0..150).map(|_| page(id.to_hex().into())).collect();
        insert(&database, "pages", pages_before).await;
        let version = doc! { "version": page(id.to_hex().into()) };
        insert(&database, "_pages_versions", vec![version]).await;
        let globals = vec![
            doc! { "globalType": "site", "who": id.to_hex() },
            doc! { "globalType": "other", "who": id.to_hex() },
        ];
        insert(&database, "globals", globals).await;
        let migrations = calls(PredefinedMigration::RelationshipsV2V3, None);
        migrated(pages(db.migrations(migrations))).await.unwrap();
        let pages = stored(&database, "pages").await;
        assert_eq!(pages.len(), 150);
        for found in pages {
            assert_eq!(without_id(found), page(id.into()));
        }
        let version = stored(&database, "_pages_versions").await.remove(0);
        assert_eq!(version.get_document("version").unwrap(), &page(id.into()));
        let globals = stored(&database, "globals").await;
        assert_eq!(globals[0].get("who"), Some(&id.into()));
        assert_eq!(globals[1].get("who"), Some(&id.to_hex().into()));
    })
    .await;
}

#[tokio::test]
async fn newest_versions_are_marked() {
    with_database("latest", async |db, database| {
        let (one, two) = (ObjectId::new(), ObjectId::new());
        let day = |day: i64| mongodb::bson::DateTime::from_millis(day * 86_400_000);
        let versions = [(one, 1), (one, 3), (one, 2), (two, 1)];
        let versions = versions.map(|(parent, at)| {
            doc! { "parent": parent, "updatedAt": day(at), "version": { "title": at } }
        });
        insert(&database, "_posts_versions", versions.to_vec()).await;
        let versions = [1, 2].map(|at| doc! { "updatedAt": day(at), "version": {} });
        insert(&database, "_site_versions", versions.to_vec()).await;
        let config = |db: MongoDb| {
            let versions = CollectionVersions::default().drafts(true);
            let posts = Collection::new("posts")
                .versions(versions)
                .field(text("title"));
            let versions = GlobalVersions::default().drafts(true);
            let site = Global::new("site").versions(versions).field(text("title"));
            Config::new("secret", db).collection(posts).global(site)
        };
        let migrations = calls(PredefinedMigration::VersionsV1V2, None);
        migrated(config(db.migrations(migrations))).await.unwrap();
        let is_latest = |versions: Vec<Document>| -> Vec<bool> {
            versions
                .iter()
                .map(|version| version.get_bool("latest").unwrap_or_default())
                .collect()
        };
        let posts = is_latest(stored(&database, "_posts_versions").await);
        assert_eq!(posts, [false, true, false, true]);
        assert_eq!(
            is_latest(stored(&database, "_site_versions").await),
            [false, true]
        );
    })
    .await;
}

#[tokio::test]
async fn a_failed_migration_changes_nothing() {
    with_database("failed", async |db, database| {
        let change = |req: Req| async move {
            let create = cargohold::db::Create::new("people", document! { "name": "One" });
            let ctx = DbContext {
                transaction: req.transaction.clone(),
                ..DbContext::default()
            };
            req.cms.db.create(&ctx, create).await?;
            Err::<(), _>(Error::internal("stop"))
        };
        let migrations = vec![Migration::new("fails", change, |_| async {
            Ok::<_, Error>(())
        })];
        let cms = start(pages(db.migrations(migrations))).await;
        assert!(migrate(&cms, Migrate::default()).await.is_err());
        let found = cms
            .db
            .find_one(&DbContext::default(), FindOne::new("people"))
            .await;
        assert!(found.unwrap().is_none());
        assert!(stored(&database, "payload-migrations").await.is_empty());
    })
    .await;
}
