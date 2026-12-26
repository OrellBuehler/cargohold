mod common;
mod refusing;

use cargohold::{
    AccessArgs, AfterChangeArgs, AfterOperationArgs, Auth, BeforeChangeArgs, BeforeOperationArgs,
    BeforeValidateArgs, Cms, Collection, Config, Document, Error, HookOperation, Id, LocalApi,
    Login, Operation, Update, UpdateById, User, Value, array, date, db, db::DbContext, document,
    field, group, json, relationship, start, text,
};
use common::{cms, create, run};
use refusing::{Log, refusing};

fn posts() -> Collection {
    Collection::new("posts")
        .field(text("title"))
        .field(text("owner"))
        .field(group("seo").field(text("slug")).field(text("robots")))
        .update_access(|_| field("owner").equals("me"))
}

async fn stored(cms: &Cms) -> Vec<Document> {
    let args = db::Find::new("posts").sort("id").pagination(false);
    cms.db.find(&DbContext::default(), args).await.unwrap().docs
}

fn by_id(id: impl Into<Id>, data: Document) -> UpdateById {
    UpdateById::new("posts", id, data).override_access(true)
}

#[test]
fn one_document_is_updated_by_id() {
    run(async {
        let cms = cms([posts()]).await;
        for owner in ["me", "you"] {
            let data = document! {
                "title": "old",
                "owner": owner,
                "seo": { "slug": "old", "robots": "none" },
            };
            create(&cms, "posts", data).await;
        }
        let before = stored(&cms).await;
        tokio::time::sleep(std::time::Duration::from_millis(2)).await;

        let data = document! { "title": "new", "seo": { "slug": "new" } };
        let update = |id: i64| UpdateById::new("posts", id, data.clone());
        let error = cms.update_by_id(update(2)).await.unwrap_err();
        assert!(error.is("Forbidden"));
        let error = cms.update_by_id(by_id(3, data.clone())).await.unwrap_err();
        assert!(error.is("NotFound"));
        for id in [Id::Number(0), "".into(), "NaN".into()] {
            let error = cms.update_by_id(by_id(id, data.clone())).await.unwrap_err();
            assert_eq!(error.message, "Missing ID of document to update.");
        }

        let updated = cms.update_by_id(update(1)).await.unwrap();
        let after = stored(&cms).await;
        assert_eq!(after, [updated.clone(), before[1].clone()]);
        assert_eq!(updated["title"], "new");
        assert_eq!(updated["owner"], "me");
        assert_eq!(updated["seo"], json!({ "slug": "new", "robots": "none" }));
        assert_eq!(updated["createdAt"], before[0]["createdAt"]);
        assert!(updated["updatedAt"].as_str() > before[0]["updatedAt"].as_str());
    });
}

#[test]
fn hooks_see_the_change() {
    run(async {
        let without_dates = |mut data: Document| {
            data.retain(|key, _| !["createdAt", "updatedAt"].contains(&key.as_str()));
            data
        };
        let log = |args: &cargohold::Req, entry: Value| {
            let mut entries = args.context.get("log").unwrap_or_else(|| json!([]));
            entries.as_array_mut().unwrap().push(entry);
            args.context.set("log", entries);
        };
        let posts = posts()
            .before_operation(move |args: BeforeOperationArgs| {
                log(&args.req, json!(["beforeOperation", args.operation]));
            })
            .before_validate(move |mut args: BeforeValidateArgs| {
                log(
                    &args.req,
                    json!([
                        "beforeValidate",
                        without_dates(args.data.clone()),
                        args.original_doc.unwrap()["title"]
                    ]),
                );
                args.data.insert("owner".into(), "hook".into());
                args.data
            })
            .before_change(move |mut args: BeforeChangeArgs| {
                assert_eq!(args.operation, Operation::Update);
                log(
                    &args.req,
                    json!(["beforeChange", without_dates(args.data.clone())]),
                );
                args.data.insert("title".into(), "changed".into());
                args.data
            })
            .after_change(move |args: AfterChangeArgs| {
                let previous = &args.previous_doc.unwrap()["title"];
                let data = without_dates((*args.data).clone());
                let entry = json!(["afterChange", data, args.doc["title"], previous]);
                log(&args.req, entry);
            })
            .after_operation(move |args: AfterOperationArgs| {
                assert_eq!(args.operation, HookOperation::UpdateById);
                log(&args.req, json!(["afterOperation"]));
            });
        let cms = cms([posts]).await;
        let req = cms.request(Default::default());
        let existing = db::Create::new("posts", document! { "title": "old" });
        let ctx = DbContext::default();
        cms.db.create(&ctx, existing).await.unwrap();

        let args = by_id(1, document! { "title": "new" });
        cms.update_by_id(args.req(&req)).await.unwrap();
        assert_eq!(
            req.context.get("log").unwrap(),
            json!([
                ["beforeOperation", "update"],
                ["beforeValidate", { "title": "new", "seo": {} }, "old"],
                ["beforeChange", { "title": "new", "seo": {}, "owner": "hook" }],
                ["afterChange", { "title": "changed", "seo": {}, "owner": "hook" }, "changed", "old"],
                ["afterOperation"],
            ])
        );
    });
}

#[test]
fn many_documents_are_updated() {
    run(async {
        let posts = posts().before_change(|args: BeforeChangeArgs| {
            match args.original_doc.unwrap().get("title") {
                Some(title) if title == "3" => Err(Error::internal("3 stays")),
                _ => Ok(()),
            }
        });
        let cms = cms([posts]).await;
        for number in 1..=5 {
            let owner = if number == 1 { "you" } else { "me" };
            let data = document! { "title": number.to_string(), "owner": owner };
            create(&cms, "posts", data).await;
        }
        let update = || {
            Update::new("posts", document! { "seo": { "slug": "x" } })
                .filter(field("id").less_than(5))
                .sort("-id")
        };
        let updated = cms.update(update().limit(1)).await.unwrap();
        assert_eq!(updated.docs[0]["title"], "4");
        assert_eq!(updated.docs.len(), 1);
        let updated = cms.update(update()).await.unwrap();
        let titles: Vec<_> = updated.docs.iter().map(|doc| &doc["title"]).collect();
        assert_eq!(titles, ["4", "2"]);
        assert_eq!(
            json!(updated.errors),
            json!([{ "id": 3, "isPublic": false, "message": "3 stays" }])
        );
        let changed: Vec<_> = stored(&cms)
            .await
            .iter()
            .map(|doc| doc["seo"]["slug"] == "x")
            .collect();
        assert_eq!(changed, [false, true, false, true, false]);

        let everything = Update::new("posts", document! {}).override_access(true);
        let error = cms.update(everything).await.unwrap_err();
        assert_eq!(
            error.message,
            "Missing 'where' query of documents to update."
        );
    });
}

#[test]
fn documents_of_a_lost_transaction_are_not_reported_as_updated() {
    run(async {
        let log = Log::default();
        let posts = Collection::new("posts")
            .field(text("title"))
            .versions(false)
            .after_operation(|args: AfterOperationArgs| {
                if args.operation == HookOperation::Update {
                    assert!(args.req.transaction.is_none());
                }
                args.result
            });
        let config = Config::new("secret", refusing(&log, "update 2")).collection(posts);
        let cms = start(config).await.unwrap();
        for title in ["a", "b", "c"] {
            create(&cms, "posts", document! { "title": title }).await;
        }
        log.lock().unwrap().clear();

        let args = Update::new("posts", document! { "title": "new" })
            .override_access(true)
            .filter(field("id").exists(true));
        let updated = cms.update(args).await.unwrap();
        assert!(updated.docs.is_empty());
        let aborted = "the transaction is aborted";
        assert_eq!(
            json!(updated.errors),
            json!([
                { "id": 2, "isPublic": false, "message": "update 2 is refused" },
                { "id": 1, "isPublic": false, "message": aborted },
                { "id": 3, "isPublic": false, "message": aborted },
            ])
        );
        let log = log.lock().unwrap();
        assert_eq!(log.first().unwrap(), "begin");
        assert_eq!(log.last().unwrap(), "rollback");
    });
}

#[test]
fn bulk_edits_can_be_disabled() {
    run(async {
        let cms = cms([posts().disable_bulk_edit(true)]).await;
        let update = || Update::new("posts", document! {}).filter(field("id").exists(true));
        let error = cms.update(update()).await.unwrap_err();
        assert_eq!(error.message, "Collection posts has disabled bulk edit");
        assert_eq!(error.status, 403);
        cms.update(update().override_access(true)).await.unwrap();
    });
}

#[test]
fn moving_to_the_trash_needs_delete_access() {
    run(async {
        let posts = Collection::new("posts")
            .field(text("title"))
            .field(date("deletedAt"))
            .trash(true)
            .update_access(|_| true)
            .delete_access(|args: AccessArgs| {
                assert!(args.data.unwrap()["deletedAt"].is_string());
                field("title").equals("a")
            });
        let cms = cms([posts]).await;
        for title in ["a", "b"] {
            create(&cms, "posts", document! { "title": title }).await;
        }
        let trash = document! { "deletedAt": "2026-01-01T00:00:00.000Z" };
        let update = |id: i64| UpdateById::new("posts", id, trash.clone());
        cms.update_by_id(update(1)).await.unwrap();
        assert!(
            cms.update_by_id(update(2))
                .await
                .unwrap_err()
                .is("NotFound")
        );

        let rename = by_id(1, document! { "title": "c" });
        let error = cms.update_by_id(rename.clone()).await.unwrap_err();
        assert!(error.is("NotFound"));
        cms.update_by_id(rename.trash(true)).await.unwrap();
        let titles: Vec<_> = stored(&cms)
            .await
            .iter()
            .map(|doc| doc["title"].clone())
            .collect();
        assert_eq!(titles, ["c", "b"]);
    });
}

#[test]
fn a_locked_document_is_not_updated() {
    run(async {
        let locks = Collection::new("payload-locked-documents")
            .field(relationship("document", ["posts"]))
            .field(relationship("user", ["users"]));
        let cms = cms([posts(), locks]).await;
        create(&cms, "posts", document! { "title": "a" }).await;
        let lock = document! {
            "document": { "relationTo": "posts", "value": 1 },
            "user": { "relationTo": "users", "value": 7 },
        };
        create(&cms, "payload-locked-documents", lock).await;

        let update = |user: i64| {
            by_id(1, document! { "title": "b" })
                .override_lock(false)
                .user(User::new("users", document! { "id": user }))
        };
        let error = cms.update_by_id(update(8)).await.unwrap_err();
        assert!(error.is("Locked"));
        assert_eq!(
            error.message,
            "Document with ID 1 is currently locked by another user and cannot be updated."
        );
        cms.update_by_id(update(7)).await.unwrap();
        cms.update_by_id(update(8)).await.unwrap();
    });
}

#[test]
fn rows_get_an_id_of_their_own_in_each_document() {
    run(async {
        let posts = Collection::new("posts").field(array("rows").field(text("title")));
        let cms = cms([posts]).await;
        let rows = |ids: [&str; 2]| json!(ids.map(|id| json!({ "id": id, "title": id })));
        for ids in [["a", "b"], ["c", "d"]] {
            create(&cms, "posts", document! { "rows": rows(ids) }).await;
        }
        let args = Update::new("posts", document! { "rows": rows(["a", "x"]) })
            .override_access(true)
            .filter(field("id").exists(true));
        cms.update(args).await.unwrap();
        let docs = stored(&cms).await;
        let id = |doc: usize, row: usize| docs[doc]["rows"][row].get("id").cloned();
        assert_eq!(id(0, 0).unwrap(), "a");
        assert_ne!(id(1, 0).unwrap_or_default(), "a");
        assert_ne!(id(0, 1).unwrap_or_default(), "x");
        assert_ne!(id(1, 1).unwrap_or_default(), "x");
    });
}

#[test]
fn lists_become_rows_and_groups_when_many_documents_are_updated() {
    run(async {
        let posts = posts().field(array("rows").field(text("title")));
        let cms = cms([posts]).await;
        let seo = json!({ "slug": "old", "robots": "none" });
        create(&cms, "posts", document! { "seo": seo.clone() }).await;
        let data = document! { "rows": [[], ["x"], "x", null], "seo": [] };
        cms.update_by_id(by_id(1, data.clone())).await.unwrap();
        assert_eq!(stored(&cms).await[0]["rows"], json!([]));

        let args = Update::new("posts", data)
            .override_access(true)
            .filter(field("id").equals(1));
        cms.update(args).await.unwrap();
        let docs = stored(&cms).await;
        assert_eq!(docs[0]["rows"].as_array().unwrap().len(), 2);
        assert_eq!(docs[0]["seo"], seo);
    });
}

#[test]
fn a_user_gets_a_new_password() {
    run(async {
        let users = Collection::new("users").auth(Auth::default());
        let cms = cms([users]).await;
        let data = document! { "email": "dev@example.com", "password": "old password" };
        create(&cms, "users", data).await;
        let login = async |password: &str| {
            let data = document! { "email": "dev@example.com", "password": password };
            cms.login(Login::new("users", data)).await.is_ok()
        };
        assert!(login("old password").await);

        let data = document! { "password": "new password" };
        let update = UpdateById::new("users", 1, data).override_access(true);
        let updated = cms.update_by_id(update).await.unwrap();
        assert_eq!(updated.get("password"), None);
        assert!(!login("old password").await);
        assert!(login("new password").await);
        let user = db::FindOne::new("users");
        let user = cms.db.find_one(&DbContext::default(), user).await;
        assert_eq!(user.unwrap().unwrap().get("password"), None);
    });
}
