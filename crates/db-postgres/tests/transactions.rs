mod common;

use std::time::Duration;

use cargohold::{
    Cms, Collection, Config, Document, Error, Req, RequestOptions, TransactionId, Value,
    db::{Count, Create, DbContext, Execute, Find, UpdateOne},
    document, field, relationship, text,
};
use cargohold_db_postgres::Postgres;
use common::{start_app, with_database, with_url};
use tokio::time::{sleep, timeout};

async fn app(db: Postgres) -> Cms {
    let categories = Collection::new("categories")
        .versions(false)
        .field(text("title"));
    let posts = Collection::new("posts")
        .versions(false)
        .field(text("title"))
        .field(relationship("category", "categories"));
    let config = Config::new("secret", db)
        .collection(categories)
        .collection(posts);
    start_app(config).await.unwrap()
}

async fn begin(cms: &Cms) -> (TransactionId, DbContext) {
    let id = cms.db.begin_transaction().await.unwrap().unwrap();
    let transaction = Some(id.clone());
    (
        id,
        DbContext {
            transaction,
            ..DbContext::default()
        },
    )
}

async fn create(cms: &Cms, ctx: &DbContext, collection: &str, data: Document) -> Value {
    let created = cms
        .db
        .create(ctx, Create::new(collection, data))
        .await
        .unwrap();
    created["id"].clone()
}

async fn titles(cms: &Cms) -> Vec<(Value, Value)> {
    let found = cms
        .db
        .find(&DbContext::default(), Find::new("posts"))
        .await
        .unwrap();
    let docs = found.docs.iter();
    docs.map(|doc| (doc["id"].clone(), doc["title"].clone()))
        .collect()
}

fn claim(collection: &str, title: &str) -> UpdateOne {
    UpdateOne::new(collection, document! { "title": title })
        .filter(field("title").equals("pending"))
        .options(document! { "atomic": true })
}

#[test]
fn updates_a_document_that_an_open_transaction_refers_to() {
    with_database("updates_referenced", async |db| {
        let cms = app(db).await;
        let ctx = DbContext::default();
        let category = create(&cms, &ctx, "categories", document! { "title": "pending" }).await;
        let (referring, inner) = begin(&cms).await;
        let post = document! { "title": "referring", "category": category.clone() };
        create(&cms, &inner, "posts", post).await;
        let update = cms.db.update_one(&ctx, claim("categories", "processing"));
        let updated = timeout(Duration::from_secs(5), update).await.unwrap();
        let updated = updated.unwrap().unwrap();
        assert_eq!(updated["id"], category);
        assert_eq!(updated["title"], "processing");
        cms.db.rollback_transaction(&referring).await.unwrap();
    });
}

fn claims_after_a_competing_update(name: &str, commits: bool) {
    with_url(name, async |url, _| {
        let cms = app(cargohold_db_postgres::postgres(&url)).await;
        let ctx = DbContext::default();
        for _ in 0..2 {
            create(&cms, &ctx, "posts", document! { "title": "pending" }).await;
        }
        let (competing, inner) = begin(&cms).await;
        let first = cms
            .db
            .update_one(&inner, claim("posts", "processing"))
            .await;
        let first = first.unwrap().unwrap()["id"].clone();
        let waiting = {
            let cms = cms.clone();
            tokio::spawn(async move {
                let args = claim("posts", "claimed");
                cms.db.update_one(&DbContext::default(), args).await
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
            assert!(!waiting.is_finished());
            sleep(Duration::from_millis(10)).await;
        }
        if commits {
            cms.db.commit_transaction(&competing).await.unwrap();
        } else {
            cms.db.rollback_transaction(&competing).await.unwrap();
        }
        let claimed = waiting.await.unwrap().unwrap().unwrap();
        assert_eq!(claimed["id"] == first, !commits);
        let other = if commits { "processing" } else { "pending" };
        for (id, title) in titles(&cms).await {
            assert_eq!(
                title,
                if id == claimed["id"] {
                    "claimed"
                } else {
                    other
                }
            );
        }
    });
}

#[test]
fn claims_another_document_after_a_competing_update_commits() {
    claims_after_a_competing_update("competing_commits", true);
}

#[test]
fn claims_the_same_document_after_a_competing_update_rolls_back() {
    claims_after_a_competing_update("competing_rolls_back", false);
}

#[test]
fn gives_up_a_transaction_whose_work_is_dropped() {
    with_database("abandoned", async |db| {
        let cms = app(db.max_connections(1)).await;
        let slow = |statement: &'static str| {
            let req: Req = cms.request(RequestOptions::default());
            async move {
                let work = req.transaction(|req| async move {
                    let ctx = DbContext {
                        transaction: req.transaction.clone(),
                        ..DbContext::default()
                    };
                    let post = Create::new("posts", document! { "title": "abandoned" });
                    req.cms.db.create(&ctx, post).await?;
                    req.cms.db.execute(&ctx, Execute::new(statement)).await?;
                    sleep(Duration::from_secs(60)).await;
                    Ok::<_, Error>(())
                });
                timeout(Duration::from_millis(300), work).await.is_err()
            }
        };
        assert!(slow("select 1").await);
        assert!(titles(&cms).await.is_empty());
        assert!(slow("select 1 from pg_sleep(1)").await);
        assert!(titles(&cms).await.is_empty());
    });
}

#[test]
fn says_when_a_transaction_cannot_start() {
    with_url("cannot_start", async |url, client| {
        let cms = app(cargohold_db_postgres::postgres(&url)).await;
        let (_, name) = url.rsplit_once('/').unwrap();
        let rename = format!("alter database {name} rename to {name}_gone");
        let stop = format!(
            "select pg_terminate_backend(pid) from pg_stat_activity where datname = '{name}'"
        );
        client.batch_execute(&stop).await.unwrap();
        client.batch_execute(&rename).await.unwrap();
        sleep(Duration::from_millis(100)).await;
        let error = cms.db.begin_transaction().await.unwrap_err().to_string();
        assert!(error.contains("Cannot connect to Postgres"), "{error}");
        client
            .batch_execute(&format!("alter database {name}_gone rename to {name}"))
            .await
            .unwrap();
        assert!(cms.db.begin_transaction().await.is_ok());
    });
}

#[test]
fn says_when_nothing_was_saved() {
    with_database("failed_statement", async |db| {
        let cms = app(db).await;
        for statement in ["select 1 / 0", "insert into unknown values (1)"] {
            let (id, inner) = begin(&cms).await;
            create(&cms, &inner, "posts", document! { "title": "lost" }).await;
            let failed = cms.db.execute(&inner, Execute::new(statement)).await;
            let reason = failed.unwrap_err().message.clone();
            assert!(cms.db.count(&inner, Count::new("posts")).await.is_err());
            let error = cms.db.commit_transaction(&id).await.unwrap_err();
            assert_eq!(
                error.message,
                format!(
                    "Nothing was saved, because a statement in the transaction failed: {reason}"
                )
            );
            assert!(titles(&cms).await.is_empty());
        }
        let (id, inner) = begin(&cms).await;
        create(&cms, &inner, "posts", document! { "title": "kept" }).await;
        cms.db.commit_transaction(&id).await.unwrap();
        assert_eq!(titles(&cms).await.len(), 1);
    });
}

#[test]
fn undoes_everything_when_one_step_fails() {
    with_database("one_step_fails", async |db| {
        for (transactions, left) in [(true, 0), (false, 1)] {
            let cms = app(db.clone().transactions(transactions)).await;
            let req: Req = cms.request(RequestOptions::default());
            let work = req.transaction(|req| async move {
                let ctx = DbContext {
                    transaction: req.transaction.clone(),
                    ..DbContext::default()
                };
                create(&req.cms, &ctx, "posts", document! { "title": "first" }).await;
                Err::<(), _>(Error::internal("the second step failed"))
            });
            assert!(work.await.is_err());
            assert_eq!(titles(&cms).await.len(), left);
        }
    });
}

#[test]
fn a_transaction_that_was_rolled_back_early_is_an_error() {
    with_database("rolled_back_early", async |db| {
        let cms = app(db).await;
        let lost = Error::lost_transaction().message.clone();
        let req: Req = cms.request(RequestOptions::default());
        let work = req.transaction(|req| async move {
            let id = req.transaction.clone().unwrap();
            let ctx = DbContext {
                transaction: Some(id.clone()),
                ..DbContext::default()
            };
            create(&req.cms, &ctx, "posts", document! { "title": "first" }).await;
            req.cms.rollback_transaction(&id).await?;
            let second = Create::new("posts", document! { "title": "second" });
            Ok(req.cms.db.create(&ctx, second).await.unwrap_err())
        });
        assert_eq!(work.await.unwrap_err().message, lost);
        assert!(titles(&cms).await.is_empty());

        let id = cms.db.begin_transaction().await.unwrap().unwrap();
        cms.db.rollback_transaction(&id).await.unwrap();
        cms.db.rollback_transaction(&id).await.unwrap();
        let error = cms.db.commit_transaction(&id).await.unwrap_err();
        assert_eq!(error.message, lost);
    });
}
