use cargohold_app::{check_input, sanitize};
use cargohold_contracts::{Config, EntityConfig, I18n, IdType, Value, json};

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

#[test]
fn input_is_checked_like_in_payload() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let recorded: Value = serde_json::from_str(include_str!("input.json")).unwrap();
    let mut data = recorded["config"].clone();
    data["db"] = json!({ "$adapter": "postgres" });
    data["secret"] = "secret".into();
    let config: Config = serde_json::from_value(data).unwrap();
    let (config, _) = runtime.block_on(sanitize(config)).unwrap();
    let posts = config.collection("posts").unwrap();
    let entity = EntityConfig::Collection(posts.clone());
    let i18n = I18n::default();
    let mut wrong = Vec::new();
    for case in recorded["data"].as_array().unwrap() {
        let data = case["data"].as_object().unwrap();
        let is_partial = case["partial"] == true;
        let result = check_input(&config, IdType::Number, &i18n, &entity, is_partial, data);
        let actual = result
            .err()
            .map_or(Value::Null, |error| json!(error.data)["errors"].clone());
        if actual != case["errors"] {
            wrong.push(format!(
                "{data:?}\n  {} in Payload\n  {actual} here",
                case["errors"]
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
