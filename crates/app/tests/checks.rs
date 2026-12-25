use cargohold_app::sanitize;
use cargohold_contracts::{Config, Value, json};

#[test]
fn wrong_configs_are_refused_like_in_payload() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let cases: Vec<Value> = serde_json::from_str(include_str!("wrong-configs.json")).unwrap();
    let mut wrong = Vec::new();
    for case in cases {
        let mut data = case["config"].clone();
        data["db"] = json!({ "$adapter": "postgres" });
        data["secret"] = "secret".into();
        let config: Config = serde_json::from_value(data).unwrap();
        let error = runtime.block_on(sanitize(config)).err();
        let actual = error.as_ref().map_or(Value::Null, |error| {
            let name = error.name.replace("APIError", "Error");
            json!({ "message": error.message, "name": name })
        });
        if actual != case["error"] {
            wrong.push(format!("{error:?} instead of {case}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
