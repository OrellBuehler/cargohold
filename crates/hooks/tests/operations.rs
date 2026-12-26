use std::{
    fmt::Debug,
    sync::{Arc, Mutex},
};

use cargohold::{
    AfterChangeArgs, Auth, Authenticate, BeforeChangeArgs, BeforeDeleteArgs, BeforeOperationArgs,
    BeforeValidateArgs, Cms, Collection, Config, Count, CountVersions, Create, Delete, DeleteById,
    Document, DocumentExt, EntityConfig, Field, FieldAccessArgs, FieldHookArgs, File, Find,
    FindById, FindDistinct, FindGlobal, FindVersionById, FindVersions, ForgotPassword, Global,
    GlobalBeforeValidateArgs, HookOperation, Id, LocalApi, LoginHookArgs, Memory, OperationArgs,
    Plugin, ReadHookArgs, RequestOptions, ResetPassword, RestoreVersion, Update, UpdateById,
    UpdateGlobal,
    db::{self, DbContext},
    document, field, group, handle, json, relationship, start, text,
};

fn run(test: impl Future<Output = ()>) {
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

#[derive(Clone)]
struct Log<T>(Arc<Mutex<Vec<T>>>);

impl<T: Debug> Log<T> {
    fn new() -> Self {
        Self(Arc::default())
    }

    fn add(&self, entry: T) {
        self.0.lock().unwrap().push(entry);
    }

    fn take(&self) -> Vec<T> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

fn posts() -> Collection {
    Collection::new("posts")
        .versions(false)
        .create_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .delete_access(|_| true)
        .field(text("title"))
}

fn menu() -> Global {
    Global::new("menu")
        .versions(false)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
}

async fn create(cms: &Cms, slug: &str, data: Document) -> Id {
    let args = Create::new(slug, data).override_access(true);
    cms.create(args).await.unwrap().id().unwrap()
}

fn titled(title: &str) -> Document {
    document! { "title": title }
}

#[test]
fn write_hooks_know_which_checks_are_skipped() {
    run(async {
        let log = Log::new();
        let posts = posts()
            .before_change({
                let log = log.clone();
                move |args: BeforeChangeArgs| log.add((args.override_access, args.override_lock))
            })
            .before_delete({
                let log = log.clone();
                move |args: BeforeDeleteArgs| log.add((args.override_access, args.override_lock))
            });
        let menu = menu().before_change({
            let log = log.clone();
            move |args: GlobalBeforeValidateArgs| {
                log.add((args.override_access, args.override_lock));
            }
        });
        let config = Config::new("secret", Memory).collection(posts).global(menu);
        let cms = start(config).await.unwrap();

        for access in [true, false] {
            let args = Create::new("posts", titled("a")).override_access(access);
            cms.create(args).await.unwrap();
            assert_eq!(log.take()[0].0, access);
            for lock in [true, false] {
                let id = create(&cms, "posts", titled("a")).await;
                let other = create(&cms, "posts", titled("b")).await;
                log.take();
                let by_id = UpdateById::new("posts", &id, titled("c"));
                let by_id = by_id.override_access(access).override_lock(lock);
                cms.update_by_id(by_id).await.unwrap();
                let many = Update::new("posts", titled("d"))
                    .filter(field("id").equals(id.clone()))
                    .override_access(access)
                    .override_lock(lock);
                cms.update(many).await.unwrap();
                let by_id = DeleteById::new("posts", &id);
                let by_id = by_id.override_access(access).override_lock(lock);
                cms.delete_by_id(by_id).await.unwrap();
                let many = Delete::new("posts")
                    .filter(field("id").equals(other.clone()))
                    .override_access(access)
                    .override_lock(lock);
                cms.delete(many).await.unwrap();
                let global = UpdateGlobal::new("menu", titled("a"));
                let global = global.override_access(access).override_lock(lock);
                cms.update_global(global).await.unwrap();
                assert_eq!(log.take(), [(access, lock); 5]);
            }
        }
    });
}

#[test]
fn before_operation_hooks_get_the_name_of_the_operation() {
    run(async {
        let log = Log::new();
        let posts = posts().before_operation({
            let log = log.clone();
            move |args: BeforeOperationArgs| log.add(args.operation)
        });
        let config = Config::new("secret", Memory).collection(posts);
        let cms = start(config).await.unwrap();
        let id = create(&cms, "posts", titled("a")).await;
        assert_eq!(log.take(), [HookOperation::Create]);
        let is_it = || field("id").equals(id.clone());

        let args = UpdateById::new("posts", &id, titled("b"));
        cms.update_by_id(args).await.unwrap();
        let args = Update::new("posts", titled("c")).filter(is_it());
        cms.update(args).await.unwrap();
        assert_eq!(log.take(), [HookOperation::Update; 2]);

        cms.find_by_id(FindById::new("posts", &id)).await.unwrap();
        cms.find(Find::new("posts")).await.unwrap();
        assert_eq!(log.take(), [HookOperation::Read; 2]);

        let args = FindDistinct::new("posts", "title");
        cms.find_distinct(args).await.unwrap();
        cms.count(Count::new("posts")).await.unwrap();
        assert_eq!(
            log.take(),
            [HookOperation::ReadDistinct, HookOperation::Count]
        );

        cms.delete_by_id(DeleteById::new("posts", &id))
            .await
            .unwrap();
        cms.delete(Delete::new("posts").filter(is_it()))
            .await
            .unwrap();
        assert_eq!(log.take(), [HookOperation::Delete; 2]);
    });
}

#[test]
fn before_operation_hooks_see_the_file_that_an_earlier_hook_changed() {
    run(async {
        let log = Log::new();
        let named = |name: &str| File {
            name: name.into(),
            ..File::default()
        };
        let renamed = named("new.txt");
        let posts = posts()
            .before_operation(move |args: BeforeOperationArgs| {
                let OperationArgs::Create(mut create) = args.args else {
                    return None;
                };
                create.file = Some(renamed.clone());
                Some(OperationArgs::Create(create))
            })
            .before_operation({
                let log = log.clone();
                move |args: BeforeOperationArgs| {
                    log.add(args.req.file.as_ref().map(|file| file.name.clone()));
                }
            });
        let config = Config::new("secret", Memory).collection(posts);
        let cms = start(config).await.unwrap();
        let args = Create::new("posts", titled("a")).file(named("old.txt"));
        cms.create(args.override_access(true)).await.unwrap();
        assert_eq!(log.take(), [Some("new.txt".to_owned())]);
    });
}

#[test]
fn before_operation_hooks_get_the_name_of_the_version_operation() {
    run(async {
        let log = Log::new();
        let posts = posts().versions(true).before_operation({
            let log = log.clone();
            move |args: BeforeOperationArgs| log.add(args.operation)
        });
        let config = Config::new("secret", Memory).collection(posts);
        let cms = start(config).await.unwrap();
        create(&cms, "posts", titled("a")).await;
        log.take();

        let args = CountVersions::new("posts").override_access(true);
        cms.count_versions(args).await.unwrap();
        assert_eq!(log.take(), [HookOperation::CountVersions]);

        let args = FindVersions::new("posts").override_access(true);
        let found = cms.find_versions(args).await.unwrap();
        let id = found.docs[0].id().unwrap();
        let args = FindVersionById::new("posts", id.clone()).override_access(true);
        cms.find_version_by_id(args).await.unwrap();
        assert_eq!(log.take(), [HookOperation::Read; 2]);

        let args = RestoreVersion::new("posts", id).override_access(true);
        cms.restore_version(args).await.unwrap();
        assert_eq!(log.take(), [HookOperation::RestoreVersion]);
    });
}

#[test]
fn hooks_get_the_definition_they_belong_to() {
    run(async {
        let log = Log::new();
        let named = |name: &'static str| {
            let log = log.clone();
            move |args: FieldHookArgs| {
                let field = args.field.name().unwrap().to_owned();
                log.add((name, args.entity.slug().to_owned(), Some(field)));
            }
        };
        let posts = Collection::new("posts")
            .versions(false)
            .field(
                text("title")
                    .before_validate(named("field"))
                    .after_read(named("field")),
            )
            .before_operation({
                let log = log.clone();
                move |args: BeforeOperationArgs| {
                    log.add(("before operation", args.entity.slug().to_owned(), None));
                }
            })
            .before_change({
                let log = log.clone();
                move |args: BeforeChangeArgs| {
                    log.add(("before change", args.collection.slug.clone(), None));
                }
            })
            .after_change({
                let log = log.clone();
                move |args: AfterChangeArgs| {
                    log.add(("after change", args.collection.slug.clone(), None));
                }
            })
            .after_read({
                let log = log.clone();
                move |args: ReadHookArgs| {
                    log.add(("after read", args.collection.slug.clone(), None));
                }
            });
        let menu = Global::new("menu")
            .versions(false)
            .field(text("label").after_read(named("field")))
            .before_change({
                let log = log.clone();
                move |args: GlobalBeforeValidateArgs| {
                    log.add(("before change", args.global.slug.clone(), None));
                }
            });
        let config = Config::new("secret", Memory).collection(posts).global(menu);
        let cms = start(config).await.unwrap();

        create(&cms, "posts", titled("a")).await;
        let posts = |name: &'static str| (name, "posts".to_owned(), None);
        let title = ("field", "posts".to_owned(), Some("title".to_owned()));
        assert_eq!(
            log.take(),
            [
                posts("before operation"),
                title.clone(),
                posts("before change"),
                title,
                posts("after read"),
                posts("after change"),
            ]
        );
        let args = UpdateGlobal::new("menu", document! { "label": "a" }).override_access(true);
        cms.update_global(args).await.unwrap();
        let label = ("field", "menu".to_owned(), Some("label".to_owned()));
        assert_eq!(
            log.take(),
            [
                label.clone(),
                ("before change", "menu".to_owned(), None),
                label
            ]
        );
    });
}

#[test]
fn field_rules_know_whose_field_it_is() {
    run(async {
        let log = Log::new();
        let rule = |name: &'static str| {
            let log = log.clone();
            move |args: FieldAccessArgs| {
                let entity = match args.entity {
                    EntityConfig::Collection(collection) => {
                        format!("collection {}", collection.slug)
                    }
                    EntityConfig::Global(global) => format!("global {}", global.slug),
                };
                log.add((name, entity));
                true
            }
        };
        let probe = |name: &'static str| -> Field { text(name).read_access(rule(name)).into() };
        let children = Collection::new("children")
            .versions(false)
            .read_access(|_| true)
            .field(probe("childRead"));
        let posts = posts()
            .field(text("create").create_access(rule("create")))
            .field(text("update").update_access(rule("update")))
            .field(probe("read"))
            .field(relationship("child", "children"));
        let menu = menu()
            .field(probe("globalRead"))
            .field(relationship("child", "children"));
        let config = Config::new("secret", Memory)
            .collection(children)
            .collection(posts)
            .global(menu);
        let cms = start(config).await.unwrap();
        let seen = |expected: &[(&'static str, &str)]| {
            let mut found = log.take();
            found.dedup();
            let expected = expected
                .iter()
                .map(|(name, entity)| (*name, entity.to_string()));
            assert_eq!(found, expected.collect::<Vec<_>>());
        };

        let child = create(&cms, "children", document! { "childRead": "a" }).await;
        let id = create(
            &cms,
            "posts",
            document! { "read": "a", "child": child.clone() },
        )
        .await;
        assert!(log.take().is_empty());

        let args = Create::new("posts", document! { "create": "a" });
        cms.create(args.depth(0)).await.unwrap();
        seen(&[("create", "collection posts"), ("read", "collection posts")]);
        let args = UpdateById::new("posts", &id, document! { "update": "a" });
        cms.update_by_id(args.depth(0)).await.unwrap();
        seen(&[("update", "collection posts"), ("read", "collection posts")]);

        let args = FindById::new("posts", &id).depth(1);
        cms.find_by_id(args).await.unwrap();
        let of_child = ("childRead", "collection children");
        seen(&[("read", "collection posts"), of_child]);
        let query = json!({ "query": "{ Posts(limit: 1) { docs { id read } } }" });
        let request = http::Request::post("/api/graphql")
            .header("host", "localhost")
            .header("content-type", "application/json")
            .body(query.to_string().into())
            .unwrap();
        let body = handle(&cms, request).await.into_body();
        let body = body.collect(usize::MAX).await.unwrap();
        assert!(body.starts_with(br#"{"data""#));
        seen(&[("read", "collection posts")]);
        let args = FindDistinct::new("posts", "read");
        cms.find_distinct(args).await.unwrap();
        seen(&[("read", "collection posts")]);

        let args = UpdateGlobal::new("menu", document! { "globalRead": "a", "child": child });
        cms.update_global(args.override_access(true)).await.unwrap();
        assert!(log.take().is_empty());
        cms.find_global(FindGlobal::new("menu").depth(1))
            .await
            .unwrap();
        seen(&[("globalRead", "global menu"), of_child]);

        cms.auth(None, Authenticate::default()).await.unwrap();
        let mut found = log.take();
        found.sort();
        found.dedup();
        let expected = [
            of_child,
            ("create", "collection posts"),
            ("globalRead", "global menu"),
            ("read", "collection posts"),
            ("update", "collection posts"),
        ];
        assert_eq!(
            found,
            expected.map(|(name, entity)| (name, entity.to_owned()))
        );
    });
}

#[test]
fn updates_drop_keys_with_a_dollar_and_keep_other_unknown_ones() {
    run(async {
        let posts = posts().field(group("nested").field(text("note")));
        let config = Config::new("secret", Memory)
            .collection(posts)
            .global(menu());
        let cms = start(config).await.unwrap();
        let id = create(&cms, "posts", titled("a")).await;
        let i18n = cms.request(RequestOptions::default()).i18n.clone();
        let ctx = DbContext {
            transaction: None,
            i18n,
        };
        let stored = async || {
            let args = db::FindOne::new("posts").filter(field("id").equals(id.clone()));
            cms.db.find_one(&ctx, args).await.unwrap().unwrap()
        };

        let data = document! {
            "title": "b",
            "extra": true,
            "nested": { "note": "c", "extra": true, "$deep": 1 },
            "$extra": { "title": "ignored" },
        };
        let args = UpdateById::new("posts", &id, data);
        cms.update_by_id(args).await.unwrap();
        let doc = stored().await;
        assert_eq!((&doc["title"], &doc["extra"]), (&"b".into(), &true.into()));
        assert_eq!(
            doc["nested"],
            json!({ "note": "c", "extra": true, "$deep": 1 })
        );
        assert_eq!(doc.get("$extra"), None);

        let data = document! { "title": "d", "$unknown": "ignored" };
        let args = Update::new("posts", data.clone()).filter(field("id").equals(id.clone()));
        cms.update(args).await.unwrap();
        let doc = stored().await;
        assert_eq!((&doc["title"], doc.get("$unknown")), (&"d".into(), None));

        cms.update_global(UpdateGlobal::new("menu", data))
            .await
            .unwrap();
        let args = db::FindGlobal::new("menu");
        let doc = cms.db.find_global(&ctx, args).await.unwrap().unwrap();
        assert_eq!((&doc["title"], doc.get("$unknown")), (&"d".into(), None));
    });
}

#[test]
fn a_new_password_logs_in_with_the_login_hooks() {
    run(async {
        let log = Log::new();
        let users = Collection::new("users")
            .versions(false)
            .auth(Auth::new())
            .field(text("greeting"))
            .before_validate({
                let log = log.clone();
                move |args: BeforeValidateArgs| log.add(args.draft)
            })
            .after_login(|args: LoginHookArgs| async move {
                let id = args.user.id().unwrap();
                let update = UpdateById::new("users", id, document! { "greeting": "hello" })
                    .req(&args.req)
                    .override_access(true);
                args.req.cms.update_by_id(update).await
            });
        let config = Config::new("secret", Memory).collection(users);
        let cms = start(config).await.unwrap();
        let account = document! { "email": "me@example.com", "password": "secret" };
        create(&cms, "users", account).await;
        log.take();

        let args = ForgotPassword::new("users", document! { "email": "me@example.com" });
        let token = cms.forgot_password(args.disable_email(true)).await.unwrap();
        log.take();
        let data = document! { "password": "another", "token": token };
        let args = ResetPassword::new("users", data).override_access(true);
        let user = cms.reset_password(args).await.unwrap().user.unwrap();
        assert_eq!(user["greeting"], "hello");
        assert_eq!(log.take(), [false, false]);
    });
}

#[test]
fn after_init_hooks_run_in_order_with_the_running_cms() {
    run(async {
        let log = Log::new();
        let hook = |name: &'static str| {
            let log = log.clone();
            move |cms: Cms| {
                let log = log.clone();
                async move {
                    create(&cms, "posts", titled(name)).await;
                    log.add(name);
                }
            }
        };
        let from_plugin = hook("plugin");
        let config = Config::new("secret", Memory)
            .collection(posts())
            .after_init(hook("config"))
            .plugin(Plugin::new(move |config: Config| {
                config.after_init(from_plugin.clone())
            }));
        let cms = start(config).await.unwrap();

        assert_eq!(log.take(), ["config", "plugin"]);
        let count = cms.count(Count::new("posts")).await.unwrap();
        assert_eq!(count.total_docs, 2);
    });
}
