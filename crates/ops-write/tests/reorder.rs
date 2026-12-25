use std::collections::BTreeMap;

use cargohold::{
    AccessArgs, Body, Cms, Collection, Config, Create, LocalApi, Memory, UpdateById, Value, db,
    document, handle, json, start, text,
};
use cargohold_fields::{order_field, set_order};
use cargohold_ops_write::reorder_endpoint;

async fn post(cms: &Cms, body: Value) -> (u16, Value) {
    let request = http::Request::post("http://localhost/api/reorder")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = handle(cms, request).await;
    let status = response.status().as_u16();
    let body = response.into_body().collect(1_000_000).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

async fn order(cms: &Cms, name: &str) -> String {
    let find = db::Find::new("tasks").sort(name).pagination(false);
    let docs = cms.db.find(&Default::default(), find).await.unwrap().docs;
    let titles = docs.iter().map(|doc| doc["title"].as_str().unwrap());
    titles.collect::<Vec<_>>().join(" ")
}

#[test]
fn documents_can_be_moved() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let fields = vec![
            ("_order".to_string(), None),
            ("_byList".to_string(), Some("list".to_string())),
        ];
        let tasks = Collection::new("tasks")
            .field(order_field("_order"))
            .field(order_field("_byList"))
            .field(text("title"))
            .field(text("list"))
            .update_access(|_| true)
            .before_change(set_order(fields.clone()));
        let endpoint = reorder_endpoint(BTreeMap::from([("tasks".into(), fields)]));
        let config = Config::new("secret", Memory)
            .collection(tasks)
            .endpoint(endpoint);
        let cms = start(config).await.unwrap();
        for (title, list) in [("a", "x"), ("b", "y"), ("c", "x"), ("d", "x")] {
            let data = document! { "title": title, "list": list };
            let create = Create::new("tasks", data).override_access(true);
            let doc = cms.create(create).await.unwrap();
            assert!(doc["_order"].is_string());
        }
        assert_eq!(order(&cms, "_order").await, "a b c d");

        let target = json!({ "id": 1, "key": "a0" });
        let body = json!({
            "collectionSlug": "tasks",
            "docsToMove": [4, 3],
            "newKeyWillBe": "greater",
            "orderableFieldName": "_order",
            "target": target,
        });
        let (status, answer) = post(&cms, body.clone()).await;
        assert_eq!((status, &answer["success"]), (200, &true.into()));
        assert_eq!(answer["orderValues"], json!(["a09", "a0i"]));
        assert_eq!(order(&cms, "_order").await, "a d c b");

        let mut body = body;
        body["orderableFieldName"] = "_byList".into();
        body["docsToMove"] = json!([1]);
        body["target"] = json!({ "id": 3, "key": "pending" });
        assert_eq!(post(&cms, body.clone()).await.0, 200);
        let update = UpdateById::new("tasks", 1, document! {}).override_access(true);
        assert_eq!(cms.update_by_id(update).await.unwrap()["_byList"], "a1i");

        body["orderableFieldName"] = "title".into();
        let (status, answer) = post(&cms, body).await;
        assert_eq!(status, 400);
        assert_eq!(answer["error"], "title is not configured for ordering");
    });
}

#[test]
fn a_refused_move_changes_no_document() {
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let fields = vec![("_order".to_string(), None)];
        let may_move = |args: AccessArgs| {
            let data = args.data.unwrap_or_default();
            args.id != Some(2.into()) || !data.contains_key("_order")
        };
        let tasks = Collection::new("tasks")
            .field(order_field("_order"))
            .field(text("title"))
            .update_access(may_move)
            .before_change(set_order(fields.clone()));
        let endpoint = reorder_endpoint(BTreeMap::from([("tasks".into(), fields)]));
        let config = Config::new("secret", Memory)
            .collection(tasks)
            .endpoint(endpoint);
        let cms = start(config).await.unwrap();
        for title in ["a", "b", "c"] {
            let data = document! { "title": title };
            let create = Create::new("tasks", data).override_access(true);
            cms.create(create).await.unwrap();
        }

        let mut body = json!({
            "collectionSlug": "tasks",
            "docsToMove": [1, 2],
            "newKeyWillBe": "greater",
            "orderableFieldName": "_order",
            "target": { "id": 3, "key": "a2" },
        });
        assert_eq!(post(&cms, body.clone()).await.0, 403);
        assert_eq!(order(&cms, "_order").await, "a b c");
        body["docsToMove"] = json!([1]);
        assert_eq!(post(&cms, body).await.0, 200);
        assert_eq!(order(&cms, "_order").await, "b c a");
    });
}
