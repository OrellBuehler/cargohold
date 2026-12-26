use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cargohold::{
    AccessArgs, Cms, Collection, CollectionVersions, Config, Create, Document, DocumentExt, Drafts,
    Find, FindGlobal, Function, Global, GlobalVersions, LocalApi, Memory, QueryPresetConstraint,
    QueryPresetConstraints, QueryPresets, QueueJob, Req, RequestOptions, RunJobs, UpdateById,
    UpdateGlobal, User, Value, document, js_date_string, json, start, text,
};

fn run<F: Future<Output = ()>>(config: Config, test: impl FnOnce(Cms) -> F) {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        test(start(config).await.unwrap()).await;
    });
}

fn users() -> Collection {
    Collection::new("users").auth(true).field(text("role"))
}

async fn user(cms: &Cms, role: &str) -> User {
    let data =
        document! { "email": format!("{role}@example.com"), "password": "test", "role": role };
    let create = Create::new("users", data).override_access(true);
    User::new("users", cms.create(create).await.unwrap())
}

fn request(cms: &Cms, user: &User) -> Req {
    let user = Some(Some(user.clone()));
    cms.request(RequestOptions {
        user,
        ..RequestOptions::default()
    })
}

fn pages() -> Config {
    let drafts = || Drafts::new().schedule_publish(true);
    let is_editor =
        |args: AccessArgs| args.user().and_then(|user| user.text("role")) == Some("editor");
    Config::new("secret", Memory)
        .collection(users())
        .collection(
            Collection::new("pages")
                .field(text("title"))
                .update_access(is_editor)
                .versions(CollectionVersions::new().drafts(drafts())),
        )
        .global(
            Global::new("menu")
                .field(text("title"))
                .versions(GlobalVersions::new().drafts(drafts())),
        )
}

async fn publish(cms: &Cms, input: Value) -> Option<Document> {
    let input = input.as_object().unwrap().clone();
    let job = QueueJob::new().task("schedulePublish").input(input);
    cms.queue(job.override_access(true)).await.unwrap();
    let run = RunJobs::new().override_access(true).silent(true);
    cms.run(run).await.unwrap();
    let find = Find::new("payload-jobs").override_access(true).sort("-id");
    cms.find(find).await.unwrap().docs.into_iter().next()
}

async fn status(cms: &Cms) -> Value {
    let find = Find::new("pages").override_access(true);
    cms.find(find).await.unwrap().docs[0]["_status"].clone()
}

#[test]
fn documents_are_published_on_schedule() {
    run(pages(), async |cms| {
        let create = Create::new("pages", document! { "title": "Hi" }).draft(true);
        let page = cms.create(create.override_access(true)).await.unwrap();
        let editor = user(&cms, "editor").await;
        let reader = user(&cms, "reader").await;
        let input = |kind: &str, user: Value| {
            let doc = json!({ "relationTo": "pages", "value": page["id"].to_string() });
            json!({ "type": kind, "doc": doc, "user": user })
        };
        let by = |user: &User| json!({ "relationTo": "users", "value": user["id"].clone() });

        assert_eq!(publish(&cms, input("publish", by(&editor))).await, None);
        assert_eq!(status(&cms).await, "published");
        assert_eq!(publish(&cms, input("unpublish", by(&editor))).await, None);
        assert_eq!(status(&cms).await, "draft");
        assert_eq!(publish(&cms, input("publish", Value::Null)).await, None);
        assert_eq!(status(&cms).await, "published");

        for (user, message) in [
            (by(&reader), "You are not allowed to perform this action."),
            (json!({ "relationTo": "users", "value": 99 }), "Not Found"),
            (
                editor["id"].clone(),
                "Scheduled publish job is missing the scheduling user auth collection and cannot run.",
            ),
        ] {
            let failed = publish(&cms, input("unpublish", user)).await.unwrap();
            assert_eq!(failed["error"]["message"], message);
            assert_eq!(status(&cms).await, "published");
        }
    });
}

#[test]
fn the_panel_schedules_and_the_job_publishes() {
    run(pages(), async |cms| {
        let create = Create::new("pages", document! { "title": "Hi" }).draft(true);
        let page = cms.create(create.override_access(true)).await.unwrap();
        let editor = user(&cms, "editor").await;
        let call = async |name: &str, args: Value| {
            let function = serde_json::from_value(json!({ "name": name, "args": args })).unwrap();
            let panel = &cms.operations.panel;
            panel.call(request(&cms, &editor), function).await.unwrap()
        };
        let upcoming = async || {
            let args = json!({ "collectionSlug": "pages", "id": page["id"] });
            call("get-upcoming-scheduled-publish", args).await
        };
        let schedule = async |date: &str| {
            let doc = json!({ "relationTo": "pages", "value": page["id"] });
            let args = json!({ "date": date, "doc": doc, "type": "publish" });
            call("schedule-publish", args).await
        };

        let date = "2100-01-01T00:00:00.000Z";
        assert_eq!(schedule(date).await, json!({ "message": "Success" }));
        assert!(schedule(date).await["error"].is_string());
        let planned = upcoming().await;
        assert_eq!(planned.as_array().unwrap().len(), 1);
        assert_eq!(planned[0]["waitUntil"], date);
        call("schedule-publish", json!({ "deleteID": planned[0]["id"] })).await;
        assert_eq!(upcoming().await, json!([]));

        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let soon = i64::try_from(now.as_millis()).unwrap() + 500;
        schedule(&js_date_string(soon)).await;
        assert_eq!(upcoming().await.as_array().unwrap().len(), 1);
        tokio::time::sleep(Duration::from_millis(600)).await;
        let run = RunJobs::new().override_access(true);
        cms.run(run).await.unwrap();
        assert_eq!(upcoming().await, json!([]));
        assert_eq!(status(&cms).await, "published");
    });
}

#[test]
fn globals_are_published_on_schedule() {
    run(pages(), async |cms| {
        let update = UpdateGlobal::new("menu", document! { "title": "Hi" }).draft(true);
        cms.update_global(update.override_access(true))
            .await
            .unwrap();
        for (kind, expected) in [("publish", "published"), ("unpublish", "draft")] {
            let input = json!({ "type": kind, "global": "menu" });
            assert_eq!(publish(&cms, input).await, None);
            let find = FindGlobal::new("menu").override_access(true);
            let menu = cms.find_global(find).await.unwrap().unwrap();
            assert_eq!(menu["_status"], expected);
        }
    });
}

#[test]
fn users_cannot_lock_themselves_out_of_a_preset() {
    let nobody = QueryPresetConstraint {
        access: Function::new(|_: AccessArgs| false),
        fields: Vec::new(),
        label: "Nobody".into(),
        value: "nobody".into(),
    };
    let config = Config::new("secret", Memory)
        .collection(users())
        .collection(Collection::new("pages").enable_query_presets(true))
        .query_presets(QueryPresets {
            constraints: QueryPresetConstraints {
                read: vec![nobody],
                ..QueryPresetConstraints::default()
            },
            ..QueryPresets::default()
        });
    run(config, async |cms| {
        const PRESETS: &str = "payload-query-presets";
        let req = request(&cms, &user(&cms, "editor").await);
        let titles = async || {
            let find = Find::new(PRESETS).override_access(true);
            let presets = cms.find(find).await.unwrap().docs;
            let title = |preset: &Document| preset.text("title").unwrap().to_string();
            presets.iter().map(title).collect::<Vec<_>>()
        };
        let preset = |title: &str, read: &str| {
            document! {
                "title": title,
                "relatedCollection": "pages",
                "where": { "title": { "equals": "Hi" } },
                "access": { "read": { "constraint": read } },
            }
        };
        let create = Create::new(PRESETS, preset("Mine", "onlyMe"));
        let mine = cms.create(create.req(&req)).await.unwrap();
        let expected = json!({ "or": [{ "and": [{ "title": { "equals": "Hi" } }] }] });
        assert_eq!(mine["where"], expected);

        let locked = preset("Locked", "nobody");
        let create = Create::new(PRESETS, locked.clone()).req(&req);
        let update = UpdateById::new(PRESETS, mine.id().unwrap(), locked.clone()).req(&req);
        for error in [
            cms.create(create).await.unwrap_err(),
            cms.update_by_id(update).await.unwrap_err(),
        ] {
            assert_eq!(
                error.message,
                "This action will lock you out of this preset."
            );
            assert_eq!(error.status, 403);
        }
        assert_eq!(titles().await, ["Mine"]);

        let create = Create::new(PRESETS, locked).override_access(true);
        cms.create(create).await.unwrap();
        assert_eq!(titles().await.len(), 2);
    });
}
