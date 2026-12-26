mod common;

use cargohold::{
    Block, Cms, Collection, Config, Document, DocumentExt, LocalApi, Localization, Select,
    UpdateById, Value, array, blocks, date,
    db::{Create, CreateVersion, DbContext, Execute, Find, UpdateJobs, UpdateMany, UpdateOne},
    document, field, json, relationship, text, textarea,
};
use common::{start_app, with_database};

async fn create(cms: &Cms, collection: &str, data: Document) -> Value {
    let args = Create::new(collection, data);
    let created = cms.db.create(&DbContext::default(), args).await.unwrap();
    created["id"].clone()
}

async fn all(cms: &Cms, collection: &str) -> Vec<Document> {
    let args = Find::new(collection);
    cms.db.find(&DbContext::default(), args).await.unwrap().docs
}

fn texts(rows: &Value, name: &str) -> Vec<String> {
    let rows = rows.as_array().unwrap().iter();
    rows.map(|row| row[name].as_str().unwrap().into()).collect()
}

#[test]
fn appends_rows_to_many_documents() {
    with_database("appends_rows", async |db| {
        let posts = Collection::new("posts")
            .versions(false)
            .field(text("title"))
            .field(array("notes").field(text("note")));
        let cms = start_app(Config::new("secret", db).collection(posts))
            .await
            .unwrap();
        for note in ["first", "second"] {
            create(
                &cms,
                "posts",
                document! { "title": "old", "notes": [{ "id": "1", "note": note }] },
            )
            .await;
        }
        let data =
            document! { "title": "new", "notes": { "$push": { "id": "2", "note": "added" } } };
        let args = UpdateMany::new("posts", data);
        let updated = cms
            .db
            .update_many(&DbContext::default(), args)
            .await
            .unwrap()
            .unwrap();
        for posts in [updated, all(&cms, "posts").await] {
            let mut notes: Vec<_> = posts
                .iter()
                .map(|post| texts(&post["notes"], "note"))
                .collect();
            notes.sort();
            assert_eq!(notes, [["first", "added"], ["second", "added"]]);
            assert!(posts.iter().all(|post| post["title"] == "new"));
        }
    });
}

#[test]
fn claims_jobs_once_and_appends_to_their_log() {
    with_database("claims_jobs", async |db| {
        let jobs = Collection::new("payload-jobs")
            .versions(false)
            .field(text("processingToken"))
            .field(date("processingUntil"))
            .field(array("log").field(text("state")));
        let cms = start_app(Config::new("secret", db).collection(jobs))
            .await
            .unwrap();
        let db = &cms.db;
        let ctx = DbContext::default();
        create(
            &cms,
            "payload-jobs",
            document! { "log": [{ "id": "1", "state": "failed" }] },
        )
        .await;

        let claim = |token: &str| {
            let until = "2999-01-01T00:00:00.000Z";
            let data = document! { "processingToken": token, "processingUntil": until };
            let db = cms.db.clone();
            tokio::spawn(async move {
                let args = UpdateJobs::new(data);
                let jobs = db.update_jobs(&DbContext::default(), args).await;
                jobs.unwrap().unwrap().len()
            })
        };
        let claims = [claim("a"), claim("b"), claim("c")];
        let mut claimed = 0;
        for claim in claims {
            claimed += claim.await.unwrap();
        }
        assert_eq!(claimed, 1);

        let log = json!({ "$push": { "id": "2", "state": "succeeded" } });
        let args = UpdateJobs::new(document! { "log": log });
        let jobs = db.update_jobs(&ctx, args).await.unwrap().unwrap();
        for jobs in [jobs, all(&cms, "payload-jobs").await] {
            assert_eq!(texts(&jobs[0]["log"], "state"), ["failed", "succeeded"]);
            assert!(jobs[0]["processingToken"].is_string());
        }
    });
}

#[test]
fn leaves_a_job_that_another_server_finished_in_the_meantime() {
    with_database("finished_jobs", async |db| {
        let jobs = Collection::new("payload-jobs")
            .versions(false)
            .field(text("processingToken"))
            .field(date("processingUntil"))
            .field(date("completedAt"));
        let cms = start_app(Config::new("secret", db).collection(jobs))
            .await
            .unwrap();
        let job = create(&cms, "payload-jobs", document! {}).await;
        let ctx = DbContext::default();

        let other = cms.db.begin_transaction().await.unwrap();
        let inner = DbContext {
            transaction: other.clone(),
            ..DbContext::default()
        };
        let mut finish = UpdateJobs::new(document! { "completedAt": "2026-01-01T00:00:00.000Z" });
        finish.filter = field("id").equals(job);
        cms.db.update_jobs(&inner, finish).await.unwrap();

        let claim = {
            let db = cms.db.clone();
            tokio::spawn(async move {
                let until = "2999-01-01T00:00:00.000Z";
                let mut args =
                    UpdateJobs::new(document! { "processingToken": "a", "processingUntil": until });
                args.filter = field("completedAt").exists(false);
                db.update_jobs(&DbContext::default(), args).await
            })
        };
        let blocked = "select 1 from pg_locks where not granted";
        while cms
            .db
            .execute(&ctx, Execute::new(blocked))
            .await
            .unwrap()
            .is_empty()
        {
            assert!(!claim.is_finished());
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        cms.db.commit_transaction(&other.unwrap()).await.unwrap();
        assert_eq!(claim.await.unwrap().unwrap().unwrap().len(), 0);
        assert!(all(&cms, "payload-jobs").await[0]["processingToken"].is_null());
    });
}

#[test]
fn stores_blocks_as_json() {
    with_database("blocks_as_json", async |db| {
        let note = || Block::new("note").field(text("text"));
        let posts = Collection::new("posts")
            .versions(false)
            .field(blocks("blocks").block(note()))
            .field(blocks("translated").block(note()).localized());
        let config = Config::new("secret", db.blocks_as_json(true))
            .localization(Localization::new(["en", "es"].map(Into::into), "en"))
            .collection(posts);
        let cms = start_app(config).await.unwrap();
        let blocks = |text: &str| json!([{ "blockType": "note", "text": text }]);
        let post = document! { "blocks": blocks("one"), "translated": blocks("text") };
        let args = cargohold::Create::new("posts", post).override_access(true);
        let created = cms.create(args).await.unwrap();
        assert_eq!(created["blocks"][0]["text"], "one");
        assert_eq!(created["translated"][0]["text"], "text");

        let post = document! { "blocks": blocks("two"), "translated": blocks("texto") };
        let args = UpdateById::new("posts", created.id().unwrap(), post)
            .locale("es")
            .override_access(true);
        let updated = cms.update_by_id(args).await.unwrap();
        assert_eq!(updated["blocks"][0]["text"], "two");
        assert_eq!(updated["translated"][0]["text"], "texto");

        let post = &all(&cms, "posts").await[0];
        assert_eq!(post["blocks"][0]["text"], "two");
        assert_eq!(post["translated"]["en"][0]["text"], "text");
        assert_eq!(post["translated"]["es"][0]["text"], "texto");
        let tables = "select 1 from pg_tables where tablename like '%blocks%'";
        let tables = cms
            .db
            .execute(&DbContext::default(), Execute::new(tables))
            .await;
        assert!(tables.unwrap().is_empty());
    });
}

#[test]
fn reads_a_shared_block_in_translated_rows() {
    with_database("shared_block", async |db| {
        let note = Block::new("note").field(text("text").localized());
        let pages = Collection::new("pages")
            .versions(false)
            .field(blocks("layout").block("note"))
            .field(blocks("translated").block("note").localized());
        let config = Config::new("secret", db)
            .localization(Localization::new(["en", "es"].map(Into::into), "en"))
            .block(note)
            .collection(pages);
        let cms = start_app(config).await.unwrap();
        let translated = json!({ "en": [{ "id": "1", "blockType": "note", "text": "one" }] });
        create(&cms, "pages", document! { "translated": translated }).await;
        let page = &all(&cms, "pages").await[0];
        assert_eq!(page["translated"]["en"][0]["text"], "one");
    });
}

#[test]
fn versions_keep_every_language_of_a_translated_field_without_a_value() {
    with_database("blank_languages", async |db| {
        let title = || text("title").localized();
        let pages = Collection::new("pages")
            .versions(true)
            .field(title())
            .field(array("rows").field(title()));
        let config = Config::new("secret", db)
            .localization(Localization::new(["en", "es"].map(Into::into), "en"))
            .collection(pages);
        let cms = start_app(config).await.unwrap();
        let args = cargohold::Create::new("pages", document! { "rows": [{}] });
        cms.create(args.override_access(true)).await.unwrap();

        let page = &all(&cms, "pages").await[0];
        assert_eq!(page["title"], json!({}));
        assert_eq!(page["rows"][0]["title"], json!({}));
        let versions = cms
            .db
            .find_versions(&DbContext::default(), Find::new("pages"))
            .await
            .unwrap();
        let version = &versions.docs[0]["version"];
        let blank = json!({ "en": null, "es": null });
        assert_eq!(version["title"], blank);
        assert_eq!(version["rows"][0]["title"], blank);
    });
}

#[test]
fn stores_a_list_in_a_text_field_like_payload() {
    with_database("list_in_text", async |db| {
        let posts = Collection::new("posts")
            .versions(false)
            .field(textarea("content"));
        let cms = start_app(Config::new("secret", db).collection(posts))
            .await
            .unwrap();
        for (list, stored) in [(json!([]), "{}"), (json!(["a\"b", 1]), r#"{"a\"b","1"}"#)] {
            let id = create(&cms, "posts", document! { "content": list }).await;
            let posts = all(&cms, "posts").await;
            let post = posts.iter().find(|post| post["id"] == id).unwrap();
            assert_eq!(post["content"], stored);
        }
    });
}

#[test]
fn lists_versions_from_the_same_moment_newest_first() {
    with_database("versions_order", async |db| {
        let pages = Collection::new("pages").versions(true).field(text("title"));
        let cms = start_app(Config::new("secret", db).collection(pages))
            .await
            .unwrap();
        let ctx = DbContext::default();
        let page = create(&cms, "pages", document! {}).await;
        for (title, minute) in [("first", 1), ("third", 3), ("second", 2)] {
            let version = CreateVersion::new(
                "pages",
                page.as_i64().unwrap(),
                document! { "title": title },
            )
            .created_at("2026-01-01T00:00:00.000Z")
            .updated_at(format!("2026-01-01T00:0{minute}:00.000Z"));
            cms.db.create_version(&ctx, version).await.unwrap();
        }
        let versions = cms.db.find_versions(&ctx, Find::new("pages")).await;
        let docs = versions.unwrap().docs;
        let titles: Vec<_> = docs.iter().map(|doc| &doc["version"]["title"]).collect();
        assert_eq!(titles, ["third", "second", "first"]);
    });
}

#[test]
fn leaves_out_links_to_unknown_collections() {
    with_database("unknown_links", async |db| {
        let to = ["posts", "tags"];
        let posts = Collection::new("posts")
            .versions(false)
            .field(relationship("one", to))
            .field(relationship("many", to).has_many(true));
        let tags = Collection::new("tags").versions(false);
        let config = Config::new("secret", db).collection(posts).collection(tags);
        let cms = start_app(config).await.unwrap();
        let tag = create(&cms, "tags", document! {}).await;
        let known = json!({ "relationTo": "tags", "value": tag });
        let unknown = json!({ "relationTo": "nope", "value": 3 });
        let post = document! { "one": known.clone(), "many": [unknown.clone(), known.clone()] };
        let id = create(&cms, "posts", post).await;
        let post = &all(&cms, "posts").await[0];
        assert_eq!(post["one"], known);
        assert_eq!(post["many"], json!([known]));

        for (many, left) in [
            (json!({ "$push": [unknown.clone()] }), json!([known])),
            (json!([unknown.clone()]), json!([])),
            (json!([known.clone()]), json!([known])),
            (json!([{ "relationTo": 1.5, "value": 1 }]), json!([])),
            (json!([known.clone()]), json!([known])),
            (json!([{ "relationTo": "tags", "value": null }]), json!([])),
        ] {
            let data = document! { "one": unknown.clone(), "many": many };
            let args = UpdateOne::new("posts", data).id(id.as_i64().unwrap());
            let ctx = DbContext::default();
            let post = cms.db.update_one(&ctx, args).await.unwrap().unwrap();
            assert_eq!(post.get("one").unwrap_or(&Value::Null), &Value::Null);
            assert_eq!(post["many"], left);
        }
    });
}

#[test]
fn reads_json_that_was_saved_as_text() {
    with_database("json_text", async |db| {
        let posts = Collection::new("posts").versions(false).field(json("data"));
        let cms = start_app(Config::new("secret", db).collection(posts))
            .await
            .unwrap();
        for (saved, read) in [
            (json!("0"), json!(0)),
            (
                json!(r#"{"b":1.0,"a":["0"]}"#),
                json!({ "b": 1, "a": ["0"] }),
            ),
            (json!("text"), json!("text")),
        ] {
            let id = create(&cms, "posts", document! { "data": saved }).await;
            let posts = all(&cms, "posts").await;
            let post = posts.iter().find(|post| post["id"] == id).unwrap();
            assert_eq!(post["data"], read);
        }
    });
}

#[test]
fn keeps_the_time_of_creation_when_an_update_empties_all_dates() {
    with_database("no_created_at", async |db| {
        let posts = Collection::new("posts").versions(false).field(date("day"));
        let events = Collection::new("events")
            .versions(false)
            .timestamps(false)
            .field(date("createdAt"));
        let config = Config::new("secret", db)
            .collection(posts)
            .collection(events);
        let cms = start_app(config).await.unwrap();
        let time = "2020-01-01T00:00:00.000Z";
        for collection in ["posts", "events"] {
            let data = document! { "createdAt": time, "day": time };
            create(&cms, collection, data).await;
        }
        for empty in [json!(""), Value::Null] {
            let data = document! { "createdAt": empty.clone(), "day": empty };
            let args = UpdateOne::new("posts", data).id(1);
            let ctx = DbContext::default();
            cms.db.update_one(&ctx, args).await.unwrap().unwrap();
            let post = &all(&cms, "posts").await[0];
            assert_eq!(post["createdAt"], time);
            assert_eq!(post.get("day").unwrap_or(&Value::Null), &Value::Null);
        }
        let args = UpdateOne::new("events", document! { "createdAt": null }).id(1);
        let ctx = DbContext::default();
        cms.db.update_one(&ctx, args).await.unwrap().unwrap();
        let event = &all(&cms, "events").await[0];
        assert_eq!(event.get("createdAt").unwrap_or(&Value::Null), &Value::Null);
    });
}

#[test]
fn keeps_a_list_with_an_odd_selection_when_another_is_read() {
    with_database("odd_selection", async |db| {
        let posts = Collection::new("posts")
            .versions(false)
            .field(text("title"))
            .field(text("one").has_many(true))
            .field(text("two").has_many(true));
        let cms = start_app(Config::new("secret", db).collection(posts))
            .await
            .unwrap();
        let post = document! { "title": "a", "one": ["1"], "two": ["2"] };
        create(&cms, "posts", post).await;
        for (two, one) in [(None, json!(["1"])), (Some(""), json!([]))] {
            let mut select = document! { "title": "", "one": "", "createdAt": false };
            if let Some(two) = two {
                select.insert("two".into(), two.into());
            }
            let args = Find::new("posts").select(Select(select));
            let page = cms.db.find(&DbContext::default(), args).await.unwrap();
            assert_eq!(page.docs[0].get("title"), None);
            assert_eq!(page.docs[0]["one"], one);
        }
    });
}

#[test]
fn fills_blank_languages_of_versions_with_the_default() {
    with_database("blank_defaults", async |db| {
        let pages = Collection::new("pages")
            .versions(true)
            .field(text("title").localized())
            .field(text("status").localized().default_value("new"));
        let config = Config::new("secret", db)
            .localization(Localization::new(["en", "es"].map(Into::into), "en"))
            .collection(pages);
        let cms = start_app(config).await.unwrap();
        let id = create(&cms, "pages", document! { "createdAt": "" }).await;
        assert_ne!(all(&cms, "pages").await[0]["createdAt"], "");
        let blank = document! { "title": {}, "status": {} };
        let version = CreateVersion::new("pages", id.as_i64().unwrap(), blank);
        let created = cms.db.create_version(&DbContext::default(), version).await;
        let version = &created.unwrap()["version"];
        assert_eq!(version["title"], json!({ "en": null, "es": null }));
        assert_eq!(version["status"], json!({ "en": "new", "es": "new" }));
    });
}
