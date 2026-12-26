mod common;

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use cargohold::{
    Access, AccessArgs, AdminAccessArgs, Block, Cms, Collection, Config, Create, DocumentExt,
    DocumentPermission, FieldAccessArgs, Global, GlobalPermission, LocalApi, Memory, Operation,
    Permission, User, Value, array, blocks, document, field, group, json, start, text,
};
use cargohold_auth::{can_access_admin, read_collection_version};

fn run<F: Future<Output = ()>>(config: Config, test: impl FnOnce(Cms) -> F) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async { test(start(config).await.unwrap()).await });
}

fn config() -> Config {
    Config::new("secret", Memory).collection(Collection::new("users").auth(true))
}

fn plain(slug: &str) -> Collection {
    Collection::new(slug)
        .authorship(false)
        .timestamps(false)
        .versions(false)
}

fn user() -> User {
    document! { "id": 1, "collection": "users" }.into()
}

async fn of_document(cms: &Cms, args: DocumentPermission) -> Value {
    let permissions = cms.document_permissions(args.user(user())).await.unwrap();
    serde_json::to_value(permissions).unwrap()
}

async fn of_collection(cms: &Cms, slug: &str) -> Value {
    of_document(cms, DocumentPermission::new(slug)).await
}

fn leaf(calls: &Arc<AtomicUsize>) -> Block {
    let calls = calls.clone();
    Block::new("leaf")
        .field(text("title").read_access(move |_: FieldAccessArgs| {
            calls.fetch_add(1, Ordering::Relaxed);
            true
        }))
        .field(text("private").read_access(|_: FieldAccessArgs| false))
}

#[test]
fn fields_inherit_from_their_parent() {
    let posts = plain("posts")
        .delete_access(|_: AccessArgs| false)
        .field(text("title"))
        .field(
            group("meta")
                .update_access(async |_: FieldAccessArgs| false)
                .field(text("locked"))
                .field(text("open").update_access(|_: FieldAccessArgs| true)),
        )
        .field(array("rows").field(text("cell")))
        .field(
            group("secret")
                .create_access(|_: FieldAccessArgs| false)
                .read_access(|_: FieldAccessArgs| false)
                .update_access(|_: FieldAccessArgs| false)
                .field(text("hidden")),
        );
    run(config().collection(posts), async |cms| {
        assert_eq!(
            of_collection(&cms, "posts").await,
            json!({
                "create": true, "read": true, "update": true, "validate": true,
                "fields": {
                    "title": true,
                    "rows": true,
                    "meta": {
                        "create": true, "read": true,
                        "fields": {
                            "locked": { "create": true, "read": true },
                            "open": true,
                        },
                    },
                },
            })
        );
    });
}

#[test]
fn only_fields_of_the_app_are_validated_like_an_update() {
    run(config(), async |cms| {
        let fields = of_collection(&cms, "users").await["fields"].clone();
        assert_eq!(fields["email"], true);
        assert_eq!(fields["salt"], json!({ "read": true, "validate": true }));
    });
}

#[test]
fn nothing_allowed_is_an_empty_answer() {
    let locked = plain("locked").field(text("title"));
    run(config().collection(locked), async |cms| {
        let args = DocumentPermission::new("locked");
        let permissions = cms.document_permissions(args.clone()).await.unwrap();
        let permissions = serde_json::to_value(permissions).unwrap();
        assert_eq!(permissions, json!({ "fields": {} }));

        let all = of_document(&cms, args).await;
        assert_eq!(all["fields"], true);

        let permissions = cms.permissions(Permission::new()).await.unwrap();
        assert!(!permissions.can_access_admin);
        assert!(!permissions.collections.contains_key("locked"));
    });
}

#[test]
fn shared_blocks_are_checked_once() {
    let calls = Arc::new(AtomicUsize::new(0));
    let parent = |slug: &str| Block::new(slug).field(blocks("children").block("leaf"));
    let pages = plain("pages").field(
        blocks("layout")
            .block(parent("first"))
            .block(parent("second")),
    );
    run(
        config().block(leaf(&calls)).collection(pages),
        async |cms| {
            let permissions = of_collection(&cms, "pages").await;
            let blocks = &permissions["fields"]["layout"]["blocks"];
            let expected = json!({
                "create": true, "read": true, "update": true, "validate": true,
                "fields": {
                    "title": true,
                    "private": { "create": true, "update": true, "validate": true },
                    "id": true,
                    "blockName": true,
                },
            });
            for parent in ["first", "second"] {
                let leaf = &blocks[parent]["fields"]["children"]["blocks"]["leaf"];
                assert_eq!(*leaf, expected);
            }
            assert_eq!(calls.load(Ordering::Relaxed), 1);
        },
    );
}

#[test]
fn recursive_blocks_end() {
    let block = |slug: &str, child: &str| {
        Block::new(slug)
            .field(text("title"))
            .field(blocks("children").block(child))
    };
    let pages = plain("pages")
        .field(blocks("editable").block("self").block("first"))
        .field(
            blocks("restricted")
                .block("self")
                .read_access(async |_: FieldAccessArgs| false),
        );
    let config = config()
        .block(block("self", "self"))
        .block(block("first", "second"))
        .block(block("second", "first"))
        .collection(pages);
    run(config, async |cms| {
        let permissions = of_collection(&cms, "pages").await;
        let editable = &permissions["fields"]["editable"]["blocks"];
        let children = |block: &Value| block["fields"]["children"]["blocks"].clone();
        let end = json!({ "fields": {} });
        assert_eq!(editable["self"]["fields"]["title"], true);
        assert_eq!(children(&editable["self"])["self"], end);
        assert_eq!(
            children(&children(&editable["first"])["second"])["first"],
            end
        );
        let restricted = &permissions["fields"]["restricted"]["blocks"]["self"];
        let title = json!({ "create": true, "update": true, "validate": true });
        assert_eq!(restricted["fields"]["title"], title);
    });
}

#[test]
fn queries_are_checked_against_the_document() {
    let posts = plain("posts")
        .update_access(|_: AccessArgs| field("status").equals("draft"))
        .field(text("status"));
    run(config().collection(posts), async |cms| {
        let filter = json!({ "permission": true, "where": { "status": { "equals": "draft" } } });
        assert_eq!(of_collection(&cms, "posts").await["update"], filter);
        for (status, expected) in [("draft", Some(&filter)), ("published", None)] {
            let create = Create::new("posts", document! { "status": status });
            let doc = cms.create(create.override_access(true)).await.unwrap();
            let args = DocumentPermission::new("posts").id(doc.id().unwrap());
            let permissions = of_document(&cms, args).await;
            assert_eq!(permissions.get("update"), expected, "{status}");
        }
    });
}

#[test]
fn equal_queries_run_once() {
    let by_status = |_: AccessArgs| field("status").equals("draft");
    let same = plain("same")
        .read_access(by_status)
        .update_access(by_status)
        .delete_access(by_status)
        .field(text("status"));
    let different = plain("different")
        .read_access(by_status)
        .update_access(|_: AccessArgs| field("status").equals("published"))
        .delete_access(|_: AccessArgs| field("status").equals("archived"))
        .field(text("status"));
    let config = config().collection(same).collection(different);
    run(config, async |cms| {
        for (slug, expected) in [("same", 1), ("different", 3)] {
            let create = Create::new(slug, document! { "status": "draft" });
            let doc = cms.create(create.override_access(true)).await.unwrap();
            let (cms, watched) = common::watch(&cms);
            let args = DocumentPermission::new(slug).id(doc.id().unwrap());
            let permissions = of_document(&cms, args.clone()).await;
            let is_allowed = |name: &str| permissions.get(name).is_some();
            assert!(is_allowed("read"));
            assert_eq!(is_allowed("update"), slug == "same");
            assert_eq!(watched.calls.lock().unwrap().len(), expected + 1, "{slug}");

            watched.calls.lock().unwrap().clear();
            assert_eq!(of_document(&cms, args.data(doc)).await, permissions);
            assert_eq!(watched.calls.lock().unwrap().len(), expected, "{slug}");
        }
    });
}

#[test]
fn base_access_comes_first() {
    let own = |_: AccessArgs| field("status").equals("published");
    let posts = plain("posts")
        .create_access(|_: AccessArgs| true)
        .read_access(own)
        .field(text("status"));
    let mut config = config().collection(posts);
    let base = &mut config.settings.base_access.collections;
    *base = std::mem::take(base)
        .create(|_: AccessArgs| field("tenant").equals("a"))
        .read(|args: AccessArgs| match &*args.slug {
            "posts" => field("tenant").equals("a").into(),
            _ => Access::Allow,
        })
        .update(|_: AccessArgs| false);
    run(config, async |cms| {
        let posts = cms.collection("posts").unwrap().clone();
        let context = cms.request(Default::default());
        let call = async |rule: &Option<cargohold::Function<AccessArgs, Access>>| {
            let args = AccessArgs::new(&context, "other");
            rule.as_ref().unwrap().call(args).await
        };
        let Access::Where(filter) = call(&posts.access.read).await.unwrap() else {
            panic!("not a query");
        };
        assert_eq!(
            serde_json::to_value(filter).unwrap(),
            json!({ "and": [
                { "tenant": { "equals": "a" } },
                { "status": { "equals": "published" } },
            ] })
        );
        let error = call(&posts.access.create).await.unwrap_err();
        assert!(error.message.contains("must return a boolean"));
        for rule in [&posts.access.update, &posts.access.validate] {
            assert!(call(rule).await.unwrap().is_denied());
        }
        let versions =
            cargohold_auth::read_collection_versions(&posts, AccessArgs::new(&context, "posts"));
        let Access::Where(filter) = versions.await.unwrap() else {
            panic!("not a query");
        };
        assert_eq!(
            serde_json::to_value(filter).unwrap(),
            json!({ "and": [
                { "version.tenant": { "equals": "a" } },
                { "version.status": { "equals": "published" } },
            ] })
        );
    });
}

#[test]
fn one_version_is_read_with_the_id_of_its_document() {
    let read = |args: AccessArgs| args.id == Some(7.into());
    let posts = plain("posts").read_access(read);
    let mut config = config().collection(posts);
    let base = &mut config.settings.base_access.collections;
    *base = std::mem::take(base).read_versions(|args: AccessArgs| args.id == Some(8.into()));
    run(config, async |cms| {
        let posts = cms.collection("posts").unwrap().clone();
        for (version, parent, is_allowed) in [(8, 7, true), (7, 7, false), (8, 8, false)] {
            let args = AccessArgs {
                id: Some(version.into()),
                ..AccessArgs::new(&cms.request(Default::default()), "posts")
            };
            let access = read_collection_version(&posts, args, Some(parent.into()));
            assert_eq!(!access.await.unwrap().is_denied(), is_allowed);
        }
    });
}

#[test]
fn base_access_closes_the_panel() {
    for is_open in [true, false] {
        let users = Collection::new("users").auth(true);
        let mut config = Config::new("secret", Memory).collection(users);
        let base = &mut config.settings.base_access.collections;
        *base = std::mem::take(base).admin(move |_: AdminAccessArgs| is_open);
        run(config, async |cms| {
            let req = cms.request(Default::default());
            let req = req.with(|parts| parts.user = Some(user()));
            assert_eq!(can_access_admin(&req).await.is_ok(), is_open);
        });
    }
}

#[test]
fn globals_have_permissions() {
    let settings = Global::new("settings")
        .update_access(|_: AccessArgs| false)
        .field(text("title"));
    run(config().global(settings), async |cms| {
        let args = GlobalPermission::new("settings").data(document! { "title": "a" });
        let permissions = cms.global_permissions(args.user(user())).await.unwrap();
        let title = json!({ "read": true });
        let permissions = serde_json::to_value(permissions).unwrap();
        assert_eq!(permissions["read"], true);
        assert_eq!(permissions["fields"]["title"], title);
        assert_eq!(permissions.get("update"), None);
    });
}

#[test]
fn rules_know_the_operation_they_are_asked_for() {
    let is_asked = |operation| move |args: AccessArgs| args.req.operation == Some(operation);
    let posts = plain("posts")
        .create_access(is_asked(Operation::Create))
        .read_access(is_asked(Operation::Read))
        .update_access(is_asked(Operation::Update))
        .delete_access(is_asked(Operation::Delete))
        .validate_access(is_asked(Operation::Validate))
        .field(
            text("title")
                .update_access(|args: FieldAccessArgs| {
                    args.req.operation == Some(Operation::Update)
                })
                .validate_access(|args: FieldAccessArgs| {
                    args.req.operation == Some(Operation::Validate)
                }),
        );
    run(config().collection(posts), async |cms| {
        assert_eq!(
            of_collection(&cms, "posts").await,
            json!({
                "fields": true,
                "create": true,
                "read": true,
                "update": true,
                "delete": true,
                "validate": true,
            })
        );
    });
}
