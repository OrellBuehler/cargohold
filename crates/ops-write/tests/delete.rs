mod common;
mod refusing;

use cargohold::{
    AfterDeleteArgs, BeforeDeleteArgs, Cms, Collection, Config, Delete, DeleteById, Error, Find,
    LocalApi, User, Value, document, field, json, relationship, start, text,
};
use common::{cms, create, run};
use refusing::{Log, refusing};

fn posts() -> Collection {
    Collection::new("posts")
        .field(text("title"))
        .field(text("owner"))
        .delete_access(|_| field("owner").equals("me"))
        .before_delete(async |args: BeforeDeleteArgs| {
            if args.id == 3.into() {
                return Err(Error::internal("3 stays"));
            }
            args.req.context.set("deleting", args.id);
            Ok(())
        })
        .after_delete(|mut args: AfterDeleteArgs| {
            let seen = args.req.context.get("deleting").unwrap_or_default();
            args.doc.insert("seen".into(), seen);
            args.doc
        })
}

async fn titles(cms: &Cms) -> Vec<Value> {
    let args = Find::new("posts").override_access(true).sort("id");
    let docs = cms.find(args).await.unwrap().docs;
    docs.iter().map(|doc| doc["title"].clone()).collect()
}

#[test]
fn one_document_is_deleted_by_id() {
    run(async {
        let cms = cms([posts()]).await;
        for (title, owner) in [("a", "me"), ("b", "you")] {
            create(&cms, "posts", document! { "title": title, "owner": owner }).await;
        }

        let error = cms.delete_by_id(DeleteById::new("posts", 2)).await;
        assert!(error.unwrap_err().is("Forbidden"));
        let error = cms.delete_by_id(DeleteById::new("posts", 3)).await;
        assert!(error.unwrap_err().is("Forbidden"));
        let args = DeleteById::new("posts", 3).override_access(true);
        assert!(cms.delete_by_id(args).await.unwrap_err().is("NotFound"));

        let deleted = cms.delete_by_id(DeleteById::new("posts", 1)).await.unwrap();
        assert_eq!(deleted["title"], "a");
        assert_eq!(deleted["seen"], 1);
        assert_eq!(titles(&cms).await, ["b"]);
        let args = DeleteById::new("posts", 2).override_access(true);
        cms.delete_by_id(args).await.unwrap();
        assert!(titles(&cms).await.is_empty());
    });
}

#[test]
fn a_failing_hook_keeps_its_document() {
    run(async {
        let cms = cms([posts()]).await;
        for number in 1..=4 {
            create(&cms, "posts", document! { "title": number.to_string() }).await;
        }
        let args = DeleteById::new("posts", 3).override_access(true);
        let error = cms.delete_by_id(args).await.unwrap_err();
        assert_eq!(error.message, "3 stays");

        let args = Delete::new("posts")
            .override_access(true)
            .filter(field("id").greater_than(2));
        let deleted = cms.delete(args).await.unwrap();
        assert_eq!(deleted.docs.len(), 1);
        assert_eq!(
            json!(deleted.errors),
            json!([{ "id": 3, "isPublic": false, "message": "3 stays" }])
        );
        assert_eq!(titles(&cms).await.last().unwrap(), "3");
    });
}

#[test]
fn a_document_locked_by_another_user_stays() {
    run(async {
        let locks = Collection::new("payload-locked-documents")
            .field(relationship("document", ["posts"]))
            .field(relationship("user", ["users"]));
        let cms = cms([posts(), locks]).await;
        for title in ["a", "b"] {
            create(&cms, "posts", document! { "title": title }).await;
        }
        let lock = document! {
            "document": { "relationTo": "posts", "value": 1 },
            "user": { "relationTo": "users", "value": 7 },
        };
        create(&cms, "payload-locked-documents", lock).await;

        let user = |id: i64| User::new("users", document! { "id": id });
        let delete = |id: i64| {
            DeleteById::new("posts", id)
                .override_access(true)
                .override_lock(false)
        };
        let message = "Document with ID 1 is currently locked and cannot be deleted.";
        let error = cms.delete_by_id(delete(1).user(user(8))).await.unwrap_err();
        assert!(error.is("Locked"));
        assert_eq!(error.message, message);
        let args = Delete::new("posts")
            .override_access(true)
            .override_lock(false)
            .filter(field("id").exists(true));
        let deleted = cms.delete(args.user(user(8))).await.unwrap();
        assert_eq!(deleted.docs.len(), 1);
        assert_eq!(deleted.errors[0].message, message);

        cms.delete_by_id(delete(1).user(user(7))).await.unwrap();
        assert!(titles(&cms).await.is_empty());
        let args = Find::new("payload-locked-documents").override_access(true);
        assert!(cms.find(args).await.unwrap().docs.is_empty());
    });
}

#[test]
fn a_refused_bulk_delete_is_rolled_back() {
    run(async {
        let log = Log::default();
        let posts = Collection::new("posts")
            .field(text("title"))
            .versions(false);
        let config = Config::new("secret", refusing(&log, "delete from posts")).collection(posts);
        let cms = start(config).await.unwrap();
        for title in ["a", "b"] {
            create(&cms, "posts", document! { "title": title }).await;
        }
        log.lock().unwrap().clear();

        let args = Delete::new("posts")
            .override_access(true)
            .filter(field("id").exists(true));
        let deleted = cms.delete(args).await.unwrap();
        assert!(deleted.docs.is_empty());
        let message =
            "Bulk delete failed for this batch of 2 documents: delete from posts is refused";
        assert_eq!(
            json!(deleted.errors),
            json!([
                { "id": 2, "isPublic": false, "message": message },
                { "id": 1, "isPublic": false, "message": message },
            ])
        );
        assert_eq!(
            *log.lock().unwrap(),
            [
                "begin",
                "delete from payload-locked-documents",
                "delete from posts",
                "rollback"
            ]
        );
        assert_eq!(titles(&cms).await, ["a", "b"]);
    });
}
