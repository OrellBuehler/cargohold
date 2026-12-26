use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use cargohold::{
    AccessArgs, BeforeOperationArgs, Cms, Collection, Config, Document, DocumentExt, Drafts, Error,
    FieldHookArgs, FindGlobal, Global, GlobalAfterChangeArgs, GlobalBeforeValidateArgs,
    GlobalReadHookArgs, GlobalVersions, LocalApi, Localization, Memory, Operation, OperationArgs,
    RequestOptions, UpdateGlobal, User, ValidateArgs, ValidateGlobal, Validity, Value,
    db::{Create, DbContext, FindGlobalVersions},
    document, field, json, now_iso, start, text,
};

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

async fn cms(global: Global) -> Cms {
    start(Config::new("secret", Memory).global(global))
        .await
        .unwrap()
}

fn menu() -> Global {
    Global::new("menu").field(text("title"))
}

fn update(data: Document) -> UpdateGlobal {
    UpdateGlobal::new("menu", data).override_access(true)
}

fn context(cms: &Cms) -> DbContext {
    let req = cms.request(RequestOptions::default());
    DbContext {
        transaction: None,
        i18n: req.i18n.clone(),
    }
}

async fn versions(cms: &Cms) -> Vec<Document> {
    let args = FindGlobalVersions::new("menu").sort("id");
    let found = cms.db.find_global_versions(&context(cms), args).await;
    found.unwrap().docs
}

#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn add(&self, entry: impl Into<String>) {
        self.0.lock().unwrap().push(entry.into());
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

#[test]
fn the_access_rule_decides_what_is_found() {
    run(async {
        let global = menu().read_access(|args: AccessArgs| match args.user() {
            Some(user) if user.collection() == "admins" => true.into(),
            Some(_) => cargohold::Access::Where(field("title").equals("open")),
            None => false.into(),
        });
        let cms = cms(global).await;
        let user = |collection: &str| RequestOptions {
            user: Some(Some(User::new(collection, document! { "id": 1 }))),
            ..RequestOptions::default()
        };
        let find = |request: RequestOptions| FindGlobal::new("menu").request(request);
        let visitor = RequestOptions::default();

        let refused = cms.find_global(find(visitor.clone())).await.unwrap_err();
        assert!(refused.is("Forbidden"));
        let quiet = find(visitor).disable_errors(true);
        assert_eq!(cms.find_global(quiet).await.unwrap(), None);
        let empty = cms.find_global(find(user("admins"))).await.unwrap();
        assert_eq!(empty.unwrap().get("title"), None);

        cms.update_global(update(document! { "title": "closed" }))
            .await
            .unwrap();
        let hidden = cms.find_global(find(user("users"))).await.unwrap();
        assert_eq!(hidden, Some(Document::new()));
        let quiet = find(user("users")).disable_errors(true);
        assert_eq!(cms.find_global(quiet).await.unwrap(), None);
        let found = cms.find_global(find(user("admins"))).await.unwrap();
        assert_eq!(found.unwrap()["title"], "closed");

        cms.update_global(update(document! { "title": "open" }))
            .await
            .unwrap();
        let found = cms.find_global(find(user("users"))).await.unwrap();
        assert_eq!(found.unwrap()["title"], "open");

        let error = cms.find_global(FindGlobal::new("none")).await.unwrap_err();
        assert_eq!(error.message, "The global with slug none can't be found.");
    });
}

#[test]
fn hooks_run_in_order_and_pass_changes_on() {
    run(async {
        let log = Log::default();
        let global = menu()
            .versions(false)
            .field(
                text("slug")
                    .before_validate(logged(&log, "field beforeValidate"))
                    .before_change(logged(&log, "field beforeChange"))
                    .after_change(logged(&log, "field afterChange"))
                    .after_read(logged(&log, "field afterRead")),
            )
            .before_operation({
                let log = log.clone();
                move |args: BeforeOperationArgs| {
                    log.add(format!("beforeOperation {:?}", args.operation));
                    match args.args {
                        OperationArgs::UpdateGlobal(mut args) => {
                            args.data.insert("title".into(), "a".into());
                            Some(OperationArgs::UpdateGlobal(args))
                        }
                        _ => None,
                    }
                }
            })
            .before_validate(append(&log, "beforeValidate", "b"))
            .before_change(append(&log, "beforeChange", "c"))
            .before_read({
                let log = log.clone();
                move |_: GlobalReadHookArgs| log.add("beforeRead")
            })
            .after_read({
                let log = log.clone();
                move |args: GlobalReadHookArgs| {
                    log.add("afterRead");
                    let mut doc = args.doc;
                    doc.insert("read".into(), true.into());
                    doc
                }
            })
            .after_change({
                let log = log.clone();
                move |args: GlobalAfterChangeArgs| {
                    let previous = args.previous_doc.unwrap();
                    let previous = previous.text("title").unwrap_or("nothing");
                    let title = args.doc.text("title").unwrap();
                    log.add(format!("afterChange {previous} {title}"));
                    let mut doc = args.doc;
                    doc.insert("sent".into(), args.data["title"].clone());
                    doc
                }
            });
        let cms = cms(global).await;
        let updated = cms.update_global(update(document! { "slug": "s" })).await;
        let updated = updated.unwrap();
        assert_eq!(updated["title"], "abc");
        assert_eq!(updated["sent"], "abc");
        assert_eq!(updated["read"], true);
        assert_eq!(updated["globalType"], "menu");
        assert_eq!(updated["createdAt"], updated["updatedAt"]);
        assert_eq!(
            log.take(),
            [
                "beforeOperation Update",
                "field afterRead",
                "field beforeValidate",
                "beforeValidate",
                "beforeChange",
                "field beforeChange",
                "field afterRead",
                "afterRead",
                "field afterChange",
                "afterChange nothing abc",
            ]
        );

        cms.update_global(update(Document::new())).await.unwrap();
        assert_eq!(log.take().last().unwrap(), "afterChange abc abc");

        let args = FindGlobal::new("menu").override_access(true);
        let found = cms.find_global(args).await.unwrap().unwrap();
        assert_eq!(found["read"], true);
        assert_eq!(
            log.take(),
            [
                "beforeOperation Read",
                "beforeRead",
                "field afterRead",
                "afterRead"
            ]
        );
    });
}

fn logged(log: &Log, name: &'static str) -> impl Fn(FieldHookArgs) + Send + Sync + 'static {
    let log = log.clone();
    move |_| log.add(name)
}

fn append(
    log: &Log,
    name: &'static str,
    letter: &'static str,
) -> impl Fn(GlobalBeforeValidateArgs) -> Document + Send + Sync + 'static {
    let log = log.clone();
    move |args| {
        log.add(name);
        assert_eq!(args.operation, Operation::Update);
        assert!(args.override_access && args.override_lock);
        let mut data = args.data;
        let title = format!("{}{letter}", data.text("title").unwrap());
        data.insert("title".into(), title.into());
        data
    }
}

#[test]
fn only_allowed_globals_are_updated() {
    run(async {
        let global = menu().update_access(|_| field("title").equals("open"));
        let cms = cms(global).await;
        let update = |title: &str| UpdateGlobal::new("menu", document! { "title": title });
        cms.update_global(update("open")).await.unwrap();
        cms.update_global(update("closed")).await.unwrap();
        let refused = cms.update_global(update("open")).await.unwrap_err();
        assert!(refused.is("Forbidden"));
    });
}

#[test]
fn drafts_wait_until_they_are_published() {
    run(async {
        let global = menu()
            .versions(GlobalVersions::new().drafts(Drafts::new()).max(2))
            .field(text("needed").required());
        let cms = cms(global).await;
        let titles = async |draft: bool| {
            let args = FindGlobal::new("menu").override_access(true).draft(draft);
            let found = cms.find_global(args).await.unwrap().unwrap();
            found.get("title").cloned()
        };
        let draft = update(document! { "title": "first" }).draft(true);
        let saved = cms.update_global(draft).await.unwrap();
        assert_eq!(saved["_status"], "draft");
        assert_eq!(titles(false).await, None);
        assert_eq!(titles(true).await, Some("first".into()));

        let publish = |data: Document| {
            let mut data = data;
            data.insert("_status".into(), "published".into());
            cms.update_global(update(data))
        };
        let error = publish(Document::new()).await.unwrap_err();
        assert!(error.is("ValidationError"));
        assert_eq!(error.data.as_ref().unwrap()["global"], "menu");
        let published = publish(document! { "needed": "x" }).await.unwrap();
        assert_eq!(published["title"], "first");
        assert_eq!(titles(false).await, Some("first".into()));

        let draft = update(document! { "title": "second" }).draft(true);
        cms.update_global(draft).await.unwrap();
        assert_eq!(titles(false).await, Some("first".into()));
        assert_eq!(titles(true).await, Some("second".into()));
        assert_eq!(versions(&cms).await.len(), 2);

        let autosave = async |title: &str| {
            tokio::time::sleep(Duration::from_millis(2)).await;
            let args = update(document! { "title": title }).draft(true);
            cms.update_global(args.autosave(true)).await
        };
        autosave("third").await.unwrap();
        let before = versions(&cms).await;
        autosave("fourth").await.unwrap();
        let after = versions(&cms).await;
        assert_eq!(before.len(), after.len());
        assert_eq!(titles(true).await, Some("fourth".into()));
    });
}

#[test]
fn a_locked_global_is_not_updated() {
    run(async {
        let locks = Collection::new("payload-locked-documents")
            .versions(false)
            .read_access(|_| true)
            .field(text("globalSlug"))
            .field(json("user"));
        let config = Config::new("secret", Memory)
            .global(menu())
            .collection(locks);
        let cms = start(config).await.unwrap();
        let lock = document! {
            "globalSlug": "menu",
            "user": { "relationTo": "users", "value": 7 },
            "updatedAt": now_iso(),
        };
        let lock = Create::new("payload-locked-documents", lock);
        cms.db.create(&context(&cms), lock).await.unwrap();

        let find = FindGlobal::new("menu").override_access(true);
        let find = find.include_lock_status(true);
        let found = cms.find_global(find.clone()).await.unwrap().unwrap();
        assert_eq!(
            (&found["_isLocked"], &found["_userEditing"]),
            (&true.into(), &7.into())
        );

        let title = || document! { "title": "a" };
        let error = cms
            .update_global(update(title()).override_lock(false))
            .await;
        assert_eq!(
            error.unwrap_err().message,
            "Global with slug \"menu\" is currently locked by another user and cannot be updated."
        );
        cms.update_global(update(title())).await.unwrap();
        let found = cms.find_global(find).await.unwrap().unwrap();
        assert_eq!(
            (&found["_isLocked"], &found["_userEditing"]),
            (&false.into(), &Value::Null)
        );
        cms.update_global(update(title()).override_lock(false))
            .await
            .unwrap();
    });
}

#[test]
fn locales_are_validated_on_their_own() {
    run(async {
        let not_bad = |args: ValidateArgs| match args.value.as_ref().and_then(Value::as_str) {
            Some("bad") => Validity::Invalid("Bad.".into()),
            _ => Validity::Valid,
        };
        let log = Log::default();
        let global = Global::new("menu")
            .versions(false)
            .validate_access(|args: AccessArgs| args.req.operation == Some(Operation::Validate))
            .field(text("title").localized().validate(not_bad))
            .field(text("shared").validate(not_bad))
            .before_change({
                let log = log.clone();
                move |args: GlobalBeforeValidateArgs| {
                    let log = log.clone();
                    async move {
                        let locale = args.req.locale.as_ref().unwrap().as_str();
                        log.add(format!("{:?} {locale}", args.operation));
                        let write = UpdateGlobal::new("menu", args.data).req(&args.req);
                        let refused = args.req.cms.update_global(write).await.unwrap_err();
                        log.add(refused.message.clone());
                        Ok::<_, Error>(None::<Document>)
                    }
                }
            });
        let localization = Localization::new(vec!["en".into(), "de".into()], "en");
        let config = Config::new("secret", Memory)
            .localization(localization)
            .global(global);
        let cms = start(config).await.unwrap();
        let validate = |data: Document| ValidateGlobal::new("menu").data(data);

        let bad = document! { "title": "bad", "shared": "bad" };
        let result = cms.validate_global(validate(bad.clone())).await.unwrap();
        assert!(!result.valid);
        assert_eq!(
            json!(result.errors),
            json!([
                { "label": "Title", "locale": "en", "message": "Bad.", "path": "title" },
                { "label": "Shared", "locale": "en", "message": "Bad.", "path": "shared" },
            ])
        );
        let refused = "Payload writes are not allowed during validation.";
        assert_eq!(log.take(), ["Validate en", refused]);

        let all = cms.validate_global(validate(bad).locales("all")).await;
        let errors = all.unwrap().errors;
        let errors: Vec<_> = errors
            .iter()
            .map(|error| (error.path.as_str(), error.locale.as_deref()))
            .collect();
        assert_eq!(
            errors,
            [
                ("title", Some("en")),
                ("shared", None),
                ("title", Some("de"))
            ]
        );
        assert_eq!(log.take().len(), 4);

        let good = validate(document! { "title": "good" });
        let result = cms
            .validate_global(good.clone().locales(["de", "de"]))
            .await;
        assert!(result.unwrap().valid);
        let error = cms.validate_global(good.locales("fr")).await.unwrap_err();
        assert_eq!(error.message, "Validation locale \"fr\" is not configured.");
        let stored = FindGlobal::new("menu").override_access(true);
        let stored = cms.find_global(stored).await.unwrap().unwrap();
        assert_eq!(stored.get("title"), None);
    });
}

#[test]
fn languages_are_published_one_by_one() {
    run(async {
        let drafts = Drafts::new().localize_status(true);
        let global = Global::new("menu")
            .versions(GlobalVersions::new().drafts(drafts))
            .field(text("title").localized());
        let localization = Localization::new(vec!["en".into(), "de".into()], "en");
        let config = Config::new("secret", Memory)
            .localization(localization)
            .global(global);
        let cms = start(config).await.unwrap();
        let find = async |draft: bool| {
            let args = FindGlobal::new("menu").override_access(true).draft(draft);
            let doc = cms.find_global(args.locale("all")).await.unwrap().unwrap();
            json!([doc.get("title"), doc.get("_status")])
        };
        let titled = |title: &str, locale: &str| {
            update(document! { "title": title, "_status": "published" }).locale(locale)
        };

        cms.update_global(titled("Menu", "en")).await.unwrap();
        let stored = find(false).await;
        assert_eq!(stored, json!([{ "en": "Menu" }, { "en": "published" }]));

        tokio::time::sleep(Duration::from_millis(2)).await;
        let draft = update(document! { "title": "Speisekarte" }).locale("de");
        cms.update_global(draft.draft(true)).await.unwrap();
        assert_eq!(find(false).await, stored);
        let both = json!({ "en": "Menu", "de": "Speisekarte" });
        assert_eq!(
            find(true).await,
            json!([both, { "en": "published", "de": "draft" }])
        );

        let all = update(Document::new()).publish_all_locales(true);
        cms.update_global(all).await.unwrap();
        let published = json!([both, { "en": "published", "de": "published" }]);
        assert_eq!(find(false).await, published);

        let without_status = update(document! { "_status": null });
        cms.update_global(without_status).await.unwrap();
        assert_eq!(find(false).await, published);

        let none = update(Document::new()).unpublish_all_locales(true);
        cms.update_global(none).await.unwrap();
        let unpublished = json!([both, { "en": "draft", "de": "draft" }]);
        assert_eq!(find(false).await, unpublished);

        let both_flags = update(Document::new())
            .publish_all_locales(true)
            .unpublish_all_locales(true);
        let error = cms.update_global(both_flags).await.unwrap_err();
        assert_eq!(
            error.message,
            "publishAllLocales and unpublishAllLocales cannot both be true."
        );
    });
}

#[test]
fn unpublishing_ignores_missing_languages() {
    run(async {
        let global = Global::new("menu")
            .versions(GlobalVersions::new().drafts(true))
            .field(text("title").localized().required());
        let config = Config::new("secret", Memory)
            .localization(Localization::new(vec!["en".into(), "de".into()], "en"))
            .global(global);
        let cms = start(config).await.unwrap();
        let draft = update(document! { "title": "Menu" }).draft(true);
        cms.update_global(draft).await.unwrap();

        let publish = update(Document::new()).publish_all_locales(true);
        let error = cms.update_global(publish).await.unwrap_err();
        assert_eq!(error.message, "The following field is invalid: Title");

        let unpublish = update(Document::new()).unpublish_all_locales(true);
        let unpublished = cms.update_global(unpublish).await.unwrap();
        assert_eq!(unpublished.get("title"), Some(&"Menu".into()));
    });
}
