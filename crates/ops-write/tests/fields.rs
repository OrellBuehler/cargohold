mod common;

use cargohold::{
    Auth, Cms, Collection, CollectionVersions, Config, Create, Document, Duplicate, FieldKind,
    Labels, LocalApi, Locale, Localization, Memory, RequestOptions, UpdateById, User, Value, db,
    document, json, number, point, slug, start, text,
};
use cargohold_fields::{clear_duplicated_slug, created_by, generate_slug, updated_by};
use common::{cms, create, run};

fn user(id: i64) -> User {
    let data = document! { "id": id, "collection": "users" };
    User::new("users", data)
}

fn author(id: i64) -> Value {
    json!({ "relationTo": "users", "value": id })
}

fn as_user(cms: &Cms, id: i64) -> cargohold::Req {
    let options = RequestOptions {
        user: Some(Some(user(id))),
        ..RequestOptions::default()
    };
    cms.request(options)
}

#[test]
fn a_document_needs_an_id_of_the_right_type() {
    run(async {
        let cms = cms([Collection::new("posts").field(number("id"))]).await;
        for data in [
            document! { "id": "x" },
            document! { "id": null },
            document! {},
        ] {
            let args = Create::new("posts", data).override_access(true);
            let error = cms.create(args).await.unwrap_err();
            assert!(error.is("ValidationError"));
            assert_eq!(error.data.as_ref().unwrap()["errors"][0]["path"], "id");
        }
        let doc = create(&cms, "posts", document! { "id": "7" }).await;
        assert_eq!(doc["id"], 7);
    });
}

#[test]
fn texts_that_are_no_numbers_leave_a_point_empty() {
    run(async {
        let cms = cms([Collection::new("posts").field(point("place"))]).await;
        for place in [json!([]), json!(["x"]), json!(["x", "y"])] {
            let doc = create(&cms, "posts", document! { "place": place }).await;
            assert_eq!(doc["place"], json!([null, null]));
        }
        let data = document! { "place": ["x", 3] };
        let args = Create::new("posts", data).override_access(true);
        let error = cms.create(args).await.unwrap_err();
        assert!(error.is("ValidationError"));
    });
}

#[test]
fn an_update_replaces_any_time_of_the_last_change() {
    run(async {
        let cms = cms([Collection::new("posts").field(text("title"))]).await;
        create(&cms, "posts", document! { "title": "a" }).await;
        for time in [json!("x"), json!([]), json!("2020-01-01T00:00:00.000Z")] {
            let data = document! { "updatedAt": time.clone() };
            let args = UpdateById::new("posts", 1, data).override_access(true);
            let doc = cms.update_by_id(args).await.unwrap();
            assert_ne!(doc["updatedAt"], time);
        }
        for data in [
            document! { "updatedAt": "x" },
            document! { "createdAt": "x" },
        ] {
            let args = Create::new("posts", data).override_access(true);
            let error = cms.create(args).await.unwrap_err();
            assert!(error.is("ValidationError"));
        }
    });
}

#[test]
fn documents_know_who_wrote_them() {
    run(async {
        let users = Collection::new("users").auth(Auth::default());
        let posts = Collection::new("posts")
            .authorship(false)
            .create_access(|_| true)
            .update_access(|_| true)
            .read_access(|_| true)
            .field(text("title"))
            .field(created_by().relation_to(["users"]))
            .field(updated_by().relation_to(["users"]));
        let cms = cms([users, posts]).await;
        let data = document! { "title": "a", "createdBy": author(2) };
        let args = Create::new("posts", data).req(&as_user(&cms, 1));
        let doc = cms.create(args.depth(0)).await.unwrap();
        assert_eq!(doc["createdBy"], author(1));
        assert_eq!(doc["updatedBy"], author(1));

        let data = document! { "createdBy": author(3) };
        let args = UpdateById::new("posts", 1, data).req(&as_user(&cms, 2));
        let doc = cms.update_by_id(args.depth(0)).await.unwrap();
        assert_eq!(doc["createdBy"], author(1));
        assert_eq!(doc["updatedBy"], author(2));

        let args = Duplicate::new("posts", 1).req(&as_user(&cms, 3));
        let doc = cms.duplicate(args.depth(0)).await.unwrap();
        assert_eq!(doc["createdBy"], author(3));
        assert_eq!(doc["updatedBy"], author(3));

        let data = document! { "createdBy": author(2), "updatedBy": null };
        let args = Create::new("posts", data)
            .override_access(true)
            .req(&as_user(&cms, 1));
        let doc = cms.create(args.depth(0)).await.unwrap();
        assert_eq!(doc["createdBy"], author(2));
        assert_eq!(
            doc.get("updatedBy").cloned().unwrap_or_default(),
            Value::Null
        );
    });
}

fn pages(is_localized: bool) -> Collection {
    let mut title = text("title");
    let mut path = slug("slug");
    if is_localized {
        title = title.localized();
        path = path.localized();
    }
    path.kind.use_as_slug = Some("title".into());
    path.base.hooks.before_change.push(generate_slug());
    path.base
        .hooks
        .before_duplicate
        .push(clear_duplicated_slug());
    Collection::new("pages")
        .labels(Labels::new("Web Page", "Web Pages"))
        .versions(CollectionVersions::new())
        .field(title)
        .field(path)
}

async fn slugs(cms: &Cms) -> Vec<Value> {
    let find = db::Find::new("pages").sort("id").pagination(false);
    let docs = cms.db.find(&Default::default(), find).await.unwrap().docs;
    docs.iter()
        .map(|doc: &Document| doc["slug"].clone())
        .collect()
}

#[test]
fn slugs_are_generated_and_unique() {
    run(async {
        let cms = cms([pages(false)]).await;
        for data in [
            document! { "title": "Hello, World" },
            document! { "title": "Hello, World" },
            document! {},
            document! { "slug": "My Own" },
        ] {
            create(&cms, "pages", data).await;
        }
        let error = Create::new("pages", document! { "slug": "my-own" }).override_access(true);
        let error = cms.create(error).await.unwrap_err();
        assert_eq!(error.message, "The following field is invalid: slug");

        let change = document! { "title": "Other" };
        let update = UpdateById::new("pages", 1, change).override_access(true);
        cms.update_by_id(update).await.unwrap();
        let copy = Duplicate::new("pages", 1).override_access(true);
        cms.duplicate(copy).await.unwrap();
        assert_eq!(
            slugs(&cms).await,
            [
                "hello-world",
                "hello-world-1",
                "web-page-1",
                "my-own",
                "web-page-2"
            ]
        );
    });
}

#[test]
fn every_locale_gets_a_slug() {
    run(async {
        let locales = ["en", "de"].map(Into::into).to_vec();
        let config = Config::new("secret", Memory)
            .localization(Localization::new(locales, "en"))
            .collection(pages(true));
        let cms = start(config).await.unwrap();
        for (title, locale) in [("One", "en"), ("Two", "de")] {
            let args = Create::new("pages", document! { "title": title })
                .override_access(true)
                .locale(Locale::Code(locale.into()));
            cms.create(args).await.unwrap();
        }
        assert_eq!(
            slugs(&cms).await,
            [
                json!({ "en": "one", "de": "web-page-1" }),
                json!({ "de": "two", "en": "web-page-1" }),
            ]
        );
        assert!(matches!(
            cms.collection("pages").unwrap().fields[1].kind,
            FieldKind::Slug(_)
        ));
    });
}
