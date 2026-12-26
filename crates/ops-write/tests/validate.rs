mod common;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use cargohold::{
    Access, AccessArgs, Auth, BeforeChangeArgs, BeforeValidateArgs, Cms, Collection,
    CollectionVersions, Config, Create, Delete, DeleteById, Document, DocumentExt, Drafts, Error,
    FieldError, FieldHookArgs, FilterLocalesArgs, Find, Id, Label, LocalApi, Locale, Locales,
    Localization, LoginWithUsername, Memory, Operation, Req, RequestOptions, Result, Update,
    UpdateById, Validate, ValidationResult, Value, array, document, field, json, start, text,
};
use common::{cms, create, run};
use http::StatusCode;

fn new(collection: &str, data: Document) -> Validate {
    Validate::new(collection).data(data).override_access(true)
}

fn stored(collection: &str, id: impl Into<Id>) -> Validate {
    Validate::new(collection).id(id).override_access(true)
}

fn places(result: &ValidationResult) -> Vec<(&str, Option<&str>)> {
    assert_eq!(result.valid, result.errors.is_empty());
    let errors = result.errors.iter();
    errors
        .map(|error| (error.path.as_str(), error.locale.as_deref()))
        .collect()
}

async fn total(cms: &Cms, collection: &str) -> usize {
    let find = Find::new(collection).override_access(true).trash(true);
    cms.find(find).await.unwrap().docs.len()
}

async fn localized(collection: Collection) -> Cms {
    let locales = ["en", "de"].map(Into::into).to_vec();
    let config = Config::new("secret", Memory)
        .localization(Localization::new(locales, "en"))
        .collection(collection);
    start(config).await.unwrap()
}

fn drafts() -> CollectionVersions {
    CollectionVersions::new().drafts(Drafts::new().validate(false))
}

#[test]
fn invalid_data_gives_errors_and_saves_nothing() {
    run(async {
        let posts = Collection::new("posts")
            .field(text("title").required())
            .field(text("summary").required())
            .field(text("kind").required().default_value("post"))
            .versions(false);
        let cms = cms([posts]).await;
        let result = cms.validate(new("posts", document! {})).await.unwrap();
        assert_eq!(places(&result), [("title", None), ("summary", None)]);

        let data = document! { "title": "a", "summary": "b" };
        let valid = cms.validate(new("posts", data.clone())).await.unwrap();
        assert!(valid.valid);
        assert_eq!(total(&cms, "posts").await, 0);

        create(&cms, "posts", data).await;
        let part = stored("posts", 1).data(document! { "title": "" });
        let result = cms.validate(part).await.unwrap();
        assert_eq!(places(&result), [("title", None)]);
        assert!(cms.validate(stored("posts", 1)).await.unwrap().valid);

        let missing = cms.validate(stored("posts", 2)).await.unwrap_err();
        assert_eq!(missing.status, StatusCode::NOT_FOUND);
        let empty = Validate::new("posts").override_access(true);
        let error = cms.validate(empty).await.unwrap_err();
        assert_eq!(error.status, StatusCode::BAD_REQUEST);
        assert_eq!(error.message, "Validation create simulation requires data.");
    });
}

#[test]
fn unique_values_are_checked() {
    run(async {
        let trim = |args: FieldHookArgs| {
            let value = args.value?;
            Some(
                value
                    .as_str()
                    .map_or(value.clone(), |text| text.trim().into()),
            )
        };
        let row = text("code").unique();
        let posts = Collection::new("posts")
            .field(text("slug").unique().before_validate(trim))
            .field(text("path").localized().unique())
            .field(array("rows").field(row))
            .trash(true)
            .versions(false);
        let cms = localized(posts).await;
        let data = document! { "slug": "used", "path": "home", "rows": [{ "code": "x" }] };
        create(&cms, "posts", data).await;

        let taken = document! { "slug": " used ", "rows": [{ "code": "y" }, { "code": "x" }] };
        let result = cms.validate(new("posts", taken)).await.unwrap();
        let en = Some("en");
        assert_eq!(places(&result), [("slug", en), ("rows.code", en)]);
        assert_eq!(result.errors[0].message, "Value must be unique");

        let path = document! { "path": "home" };
        let result = cms.validate(new("posts", path.clone())).await.unwrap();
        assert_eq!(places(&result), [("path", en)]);
        let german = new("posts", path).locales(Locales(vec![Locale::from("de")]));
        assert!(cms.validate(german).await.unwrap().valid);

        assert!(cms.validate(stored("posts", 1)).await.unwrap().valid);
        let trash = document! { "deletedAt": "2026-01-01T00:00:00.000Z" };
        let trash = UpdateById::new("posts", 1, trash).override_access(true);
        cms.update_by_id(trash).await.unwrap();
        let data = document! { "slug": "used" };
        let result = cms.validate(new("posts", data)).await.unwrap();
        assert_eq!(places(&result), [("slug", en)]);
        assert!(cms.validate(stored("posts", 1)).await.is_err());
        let trashed = stored("posts", 1).trash(true);
        assert!(cms.validate(trashed).await.unwrap().valid);
    });
}

#[test]
fn computed_labels_are_only_in_the_message() {
    run(async {
        let label = Label::new(|i18n| format!("Address ({})", i18n.language));
        let posts = Collection::new("posts")
            .field(text("slug").unique().label(label))
            .versions(drafts());
        let cms = localized(posts).await;
        let data = document! { "slug": "used", "_status": "published" };
        create(&cms, "posts", data.clone()).await;

        let result = cms.validate(new("posts", data.clone())).await.unwrap();
        let error = json!({ "locale": "en", "message": "Value must be unique", "path": "slug" });
        assert_eq!(json!(result)["errors"], json!([error]));

        let args = Create::new("posts", data).override_access(true);
        let args = args.publish_all_locales(true);
        let error = cms.create(args).await.unwrap_err();
        assert!(error.message.ends_with(" Address (en)"));
        let errors = json!([{ "message": "Value must be unique", "path": "slug" }]);
        assert_eq!(error.data.as_ref().unwrap()["errors"], errors);
    });
}

fn scoped(args: AccessArgs) -> Access {
    match args.req.context.get("scope") {
        Some(scope) => field("scope").equals(scope).into(),
        None => Access::Deny,
    }
}

fn in_scope(args: Validate, scope: &str) -> Validate {
    args.context(document! { "scope": scope })
        .override_access(false)
}

#[test]
fn access_rules_choose_the_document() {
    run(async {
        let posts = Collection::new("posts")
            .validate_access(scoped)
            .field(text("title").required())
            .field(text("scope"))
            .versions(drafts());
        let update_only = Collection::new("pages")
            .update_access(|args: AccessArgs| args.req.operation == Some(Operation::Validate))
            .field(text("title"));
        let cms = cms([posts, update_only]).await;
        let status = async |args: Validate| match cms.validate(args).await {
            Ok(result) => Ok(result.valid),
            Err(error) => Err(error.status),
        };

        let data = document! { "title": "a", "scope": "main" };
        create(&cms, "posts", data.clone()).await;
        let draft = document! { "title": "", "scope": "draft" };
        let draft = UpdateById::new("posts", 1, draft).draft(true);
        cms.update_by_id(draft.override_access(true)).await.unwrap();

        let forbidden = Err(StatusCode::FORBIDDEN);
        let main = || stored("posts", 1);
        let newest = || stored("posts", 1).draft(true);
        assert_eq!(status(in_scope(main(), "main")).await, Ok(true));
        assert_eq!(status(in_scope(main(), "draft")).await, forbidden);
        assert_eq!(status(in_scope(newest(), "draft")).await, Ok(false));
        assert_eq!(status(in_scope(newest(), "main")).await, forbidden);
        assert_eq!(status(main()).await, Ok(true));
        assert_eq!(status(newest()).await, Ok(false));
        assert_eq!(status(main().override_access(false)).await, forbidden);
        assert_eq!(
            status(in_scope(new("posts", data), "main")).await,
            forbidden
        );

        let page = new("pages", document! {}).override_access(false);
        assert_eq!(status(page).await, Ok(true));
    });
}

#[test]
fn users_need_an_email_or_username() {
    run(async {
        let login = LoginWithUsername {
            allow_email_login: true,
            require_email: false,
            require_username: false,
        };
        let users = Collection::new("users")
            .auth(Auth::new().login_with_username(login))
            .versions(false);
        let cms = cms([users]).await;
        let data = document! { "password": "secret" };
        let result = cms.validate(new("users", data)).await.unwrap();
        assert_eq!(places(&result), [("username", None), ("email", None)]);

        let user = document! { "email": "ada@example.com", "password": "secret" };
        create(&cms, "users", user).await;
        let cleared = document! { "email": "", "username": "" };
        let result = cms.validate(stored("users", 1).data(cleared)).await;
        assert_eq!(places(&result.unwrap()).len(), 2);
        assert!(cms.validate(stored("users", 1)).await.unwrap().valid);
    });
}

#[test]
fn hooks_run_as_validation() {
    run(async {
        let log = |args: &Req, step: &str| {
            let mut steps = args.context.get("steps").unwrap_or_else(|| json!([]));
            steps.as_array_mut().unwrap().push(step.into());
            args.context.set("steps", steps);
        };
        let posts = Collection::new("posts")
            .field(
                text("title")
                    .before_validate(move |args: FieldHookArgs| {
                        log(&args.req, "field before validate");
                    })
                    .before_change(move |args: FieldHookArgs| {
                        log(&args.req, "field before change");
                    }),
            )
            .before_validate(move |args: BeforeValidateArgs| {
                assert_eq!(args.operation, Operation::Validate);
                log(&args.req, "before validate");
            })
            .before_change(move |args: BeforeChangeArgs| {
                log(&args.req, "before change");
                match args.data.get("title").and_then(|title| title.as_str()) {
                    Some("invalid") => {
                        let error = FieldError {
                            label: None,
                            locale: None,
                            message: "not this title".into(),
                            path: "title".into(),
                            table_name: None,
                        };
                        Err(Error::validation(&args.req.i18n, None, None, vec![error]))
                    }
                    Some("steps") => Err(Error::internal(
                        args.req.context.get("steps").unwrap().to_string(),
                    )),
                    Some("broken") => Err(Error::internal("broken")),
                    _ => Ok(()),
                }
            })
            .versions(false);
        let cms = cms([posts]).await;
        let title = |title: &str| new("posts", document! { "title": title });

        let result = cms.validate(title("invalid")).await.unwrap();
        assert_eq!(places(&result), [("title", None)]);
        assert_eq!(result.errors[0].message, "not this title");
        let error = cms.validate(title("broken")).await.unwrap_err();
        assert_eq!(error.message, "broken");
        let steps = cms.validate(title("steps")).await.unwrap_err();
        assert_eq!(
            steps.message,
            json!(["field before validate", "before validate", "before change"]).to_string()
        );
    });
}

#[test]
fn a_draft_is_checked_only_on_request() {
    run(async {
        let posts = Collection::new("posts")
            .field(text("title").required())
            .versions(drafts());
        let cms = cms([posts]).await;
        create(&cms, "posts", document! { "title": "a" }).await;
        let draft = UpdateById::new("posts", 1, document! { "title": "" }).draft(true);
        cms.update_by_id(draft.override_access(true)).await.unwrap();

        assert!(cms.validate(stored("posts", 1)).await.unwrap().valid);
        let newest = stored("posts", 1).draft(true);
        let result = cms.validate(newest).await.unwrap();
        assert_eq!(places(&result), [("title", None)]);
    });
}

#[test]
fn publishing_all_languages_checks_each_one() {
    run(async {
        let add = |req: &Req, name: &str| {
            let runs = req.context.get(name).and_then(|runs| runs.as_i64());
            req.context.set(name, runs.unwrap_or(0) + 1);
        };
        let count = move |args: BeforeChangeArgs| add(&args.req, "runs");
        let count_reads = move |args: FieldHookArgs| add(&args.req, "reads");
        let row = text("value").localized().required();
        let posts = Collection::new("posts")
            .field(text("title").localized().required().after_read(count_reads))
            .field(array("rows").field(text("id")).field(row))
            .field(text("_status"))
            .before_change(count)
            .versions(drafts());
        let cms = localized(posts).await;
        let publish = document! { "title": "one", "_status": "published" };
        let args = Create::new("posts", publish).override_access(true);
        let all = args.clone().publish_all_locales(true);
        let error = cms.create(all).await.unwrap_err();
        assert_eq!(error.status, StatusCode::BAD_REQUEST);
        let errors = &error.data.as_ref().unwrap()["errors"];
        assert_eq!(errors.as_array().unwrap().len(), 1);
        assert_eq!(errors[0]["path"], "title");
        assert_eq!(errors[0]["locale"], "de");
        assert_eq!(total(&cms, "posts").await, 0);

        cms.create(args.publish_all_locales(false)).await.unwrap();
        let update = |locale: &str, data: Document| {
            let update = UpdateById::new("posts", 1, data).override_access(true);
            update.locale(Locale::from(locale))
        };
        let rows = document! { "rows": [{ "id": "r1", "value": "a" }] };
        cms.update_by_id(update("en", rows).draft(true))
            .await
            .unwrap();

        let publish =
            || update("en", document! { "_status": "published" }).publish_all_locales(true);
        let failed = async || {
            let error = cms.update_by_id(publish()).await.unwrap_err();
            let errors = error.data.as_ref().unwrap()["errors"].clone();
            let paths = errors.as_array().unwrap().iter();
            let paths = paths.map(|error| format!("{} {}", error["locale"], error["path"]));
            paths.collect::<Vec<_>>()
        };
        assert_eq!(
            failed().await,
            ["\"de\" \"title\"", "\"de\" \"rows.0.value\""]
        );
        let german = document! { "title": "eins", "rows": [{ "id": "r1", "value": "" }] };
        cms.update_by_id(update("de", german.clone()).draft(true))
            .await
            .unwrap();
        assert_eq!(failed().await, ["\"de\" \"rows.0.value\""]);

        let mut german = german;
        german["rows"][0]["value"] = "b".into();
        cms.update_by_id(update("de", german).draft(true))
            .await
            .unwrap();
        let req = cms.request(RequestOptions::default());
        let published = cms.update_by_id(publish().req(&req)).await.unwrap();
        assert_eq!(published["_status"], "published");
        assert_eq!(req.context.get("runs"), Some(1.into()));
        assert_eq!(req.context.get("reads"), Some(2.into()));
    });
}

#[derive(Default)]
struct Passes {
    active: usize,
    most: usize,
    started: Vec<(String, Option<Operation>, Option<Value>)>,
}

#[test]
fn each_language_is_checked_on_its_own() {
    run(async {
        let passes = Arc::new(Mutex::new(Passes::default()));
        let shared = passes.clone();
        let track = move |args: BeforeValidateArgs| {
            let passes = shared.clone();
            async move {
                let locale = args.req.locale.as_ref().unwrap().as_str().to_string();
                let marker = args.req.context.get("marker");
                args.req.context.set("marker", locale.as_str());
                {
                    let mut passes = passes.lock().unwrap();
                    passes.active += 1;
                    passes.most = passes.most.max(passes.active);
                    passes.started.push((locale, args.req.operation, marker));
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
                passes.lock().unwrap().active -= 1;
            }
        };
        let posts = Collection::new("posts")
            .field(text("title").localized().required())
            .before_validate(track)
            .versions(false);
        let available = |args: FilterLocalesArgs| {
            let mut locales = args.locales;
            if let Some(codes) = args.req.context.get("available") {
                let codes = codes.as_array().unwrap().clone();
                locales.retain(|locale| codes.contains(&locale.code.as_str().into()));
            }
            locales
        };
        let locales = ["en", "de", "es", "fr"].map(Into::into).to_vec();
        let config = Config::new("secret", Memory)
            .localization(Localization::new(locales, "en").filter_available_locales(available))
            .collection(posts);
        let cms = start(config).await.unwrap();
        let check = async |locales: Vec<Locale>, context: Document| {
            *passes.lock().unwrap() = Passes::default();
            let args = new("posts", document! { "title": "a" });
            let args = args.locales(Locales(locales)).context(context);
            assert!(cms.validate(args).await.unwrap().valid);
            let mut seen = std::mem::take(&mut *passes.lock().unwrap());
            for (_, operation, marker) in &seen.started {
                assert_eq!(*operation, Some(Operation::Validate));
                assert_eq!(*marker, Some("caller".into()));
            }
            let codes = seen.started.drain(..).map(|(locale, ..)| locale);
            (codes.collect::<Vec<_>>().join(" "), seen.most)
        };

        let caller = document! { "marker": "caller" };
        let (codes, most) = check(vec![Locale::All], caller.clone()).await;
        assert_eq!((codes.as_str(), most), ("en de es fr", 3));
        let twice = ["es", "en", "es"].map(Locale::from).to_vec();
        assert_eq!(check(twice, caller.clone()).await.0, "es en");
        let mut some = caller;
        some.insert("available".into(), json!(["en", "de"]));
        assert_eq!(check(vec![Locale::All], some).await.0, "en de");
    });
}

#[test]
fn a_validation_cannot_write() {
    run(async {
        let writes = |args: BeforeChangeArgs| async move {
            let req = args.req.clone();
            let write = args.data.text("title").unwrap_or_default().to_string();
            let data = document! { "title": "x" };
            let posts = "posts";
            let local = &req.cms;
            let result: Result<()> = match write.as_str() {
                "create" => {
                    let create = Create::new(posts, data).req(&req);
                    local.create(create).await.map(drop)
                }
                "update" => {
                    let update = Update::new(posts, data).req(&req);
                    local.update(update).await.map(drop)
                }
                "update by id" => {
                    let update = UpdateById::new(posts, 1, data).req(&req);
                    local.update_by_id(update).await.map(drop)
                }
                "delete" => {
                    let delete = Delete::new(posts).filter(field("id").equals(1)).req(&req);
                    local.delete(delete).await.map(drop)
                }
                "delete by id" => {
                    let delete = DeleteById::new(posts, 1).req(&req);
                    local.delete_by_id(delete).await.map(drop)
                }
                _ => Ok(()),
            };
            result
        };
        let posts = Collection::new("posts")
            .field(text("title"))
            .before_change(writes)
            .versions(false);
        let cms = cms([posts]).await;
        create(&cms, "posts", document! { "title": "a" }).await;
        for write in ["create", "update", "update by id", "delete", "delete by id"] {
            let args = new("posts", document! { "title": write });
            let error = cms.validate(args).await.unwrap_err();
            assert_eq!(
                error.message, "Payload writes are not allowed during validation.",
                "{write}"
            );
        }
        assert_eq!(total(&cms, "posts").await, 1);
    });
}
