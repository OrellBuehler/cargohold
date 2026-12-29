use cargohold::{
    AfterChangeArgs, AfterDeleteArgs, BulkResult, Cms, Collection, Config, Create, Delete,
    Document, Error, Find, LocalApi, Result, Start, Update, UpdateById, Value,
    db::PushSchema,
    document, field,
    js::{commit_transaction, init_transaction, kill_transaction},
    sqlite, start_with, text,
};

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

async fn change(args: AfterChangeArgs) -> Result<Document> {
    let mut req = args.req.clone();
    match args.doc["title"].as_str() {
        Some("undo") => {
            assert!(!init_transaction(&mut req).await?);
            kill_transaction(&mut req).await?;
        }
        Some("save") => commit_transaction(&mut req).await?,
        Some("refuse") => return Err(Error::internal("refused")),
        Some("log") => {
            for title in ["refuse", "kept"] {
                let log = Create::new("logs", document! { "title": title });
                let _ = req.cms.create(log.req(&req).override_access(true)).await;
            }
        }
        _ => {}
    }
    Ok(args.doc)
}

async fn app(is_alone: bool) -> Cms {
    let logs = Collection::new("logs")
        .versions(false)
        .field(text("title"))
        .after_change(change);
    let posts = Collection::new("posts")
        .versions(false)
        .field(text("key"))
        .field(text("title"))
        .after_change(async |args: AfterChangeArgs| {
            if args.doc["key"] == "b" && args.doc["title"] == "new" {
                return Err(Error::internal("refused"));
            }
            change(args).await
        })
        .after_delete(async |args: AfterDeleteArgs| match args.doc["key"] == "b" {
            true => Err(Error::internal("refused")),
            false => Ok(args.doc),
        });
    let db = sqlite(":memory:")
        .transactions(true)
        .bulk_operations_single_transaction(is_alone);
    let config = Config::new("secret", db).collection(logs).collection(posts);
    let cms = start_with(config, Start::Development(PushSchema::default()));
    let cms = cms.await.unwrap();
    for key in ["a", "b", "c"] {
        let post = Create::new("posts", document! { "key": key, "title": "old" });
        cms.create(post.override_access(true)).await.unwrap();
    }
    cms
}

async fn titles(cms: &Cms, collection: &str) -> Vec<Value> {
    let args = Find::new(collection).override_access(true).sort("id");
    let docs = cms.find(args).await.unwrap().docs;
    docs.iter().map(|doc| doc["title"].clone()).collect()
}

#[test]
fn an_operation_fails_when_a_hook_undid_its_transaction() {
    run(async {
        let cms = app(false).await;
        let update = |title: &str| {
            let args = UpdateById::new("posts", 1, document! { "title": title });
            cms.update_by_id(args.override_access(true))
        };
        let error = update("undo").await.unwrap_err();
        assert_eq!(error.message, Error::lost_transaction().message);
        assert_eq!(titles(&cms, "posts").await, ["old", "old", "old"]);

        update("save").await.unwrap();
        assert_eq!(titles(&cms, "posts").await, ["save", "old", "old"]);

        update("log").await.unwrap();
        assert_eq!(titles(&cms, "posts").await, ["log", "old", "old"]);
        assert_eq!(titles(&cms, "logs").await, ["refuse", "kept"]);
    });
}

#[test]
fn a_failing_document_undoes_only_itself_when_each_has_its_own_transaction() {
    let refused = |result: BulkResult| {
        assert_eq!(result.docs.len(), 2);
        assert!(result.docs.iter().all(|doc| doc["key"] != "b"));
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors[0].message, "refused");
        assert!(!result.errors[0].is_public);
    };
    run(async {
        for (is_alone, updated, left) in [
            (false, ["new", "new", "new"], &[][..]),
            (true, ["new", "old", "new"], &["old"][..]),
        ] {
            let cms = app(is_alone).await;
            let every = || field("id").exists(true);
            let args = Update::new("posts", document! { "title": "new" });
            let args = args.filter(every()).sort("id").override_access(true);
            refused(cms.update(args).await.unwrap());
            assert_eq!(titles(&cms, "posts").await, updated);

            let args = Delete::new("posts").filter(every()).override_access(true);
            refused(cms.delete(args).await.unwrap());
            assert_eq!(titles(&cms, "posts").await, left);
        }
    });
}
