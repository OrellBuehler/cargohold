use cargohold::{
    Cms, Document, GraphqlConfig, GraphqlOperation, GraphqlOperationArgs, IdType, Memory,
    RequestOptions, Value, json, start,
};
use serde::Deserialize;

use crate::{
    execute::{execute, find_operation},
    language::parse,
    schema::Schema,
    validate::{Options, validate},
};

#[derive(Deserialize)]
struct Case {
    query: String,
    #[serde(default)]
    variables: Document,
    operation: Option<String>,
    answer: Value,
}

fn echo(args: GraphqlOperationArgs) -> Value {
    args.args.into()
}

fn data(args: GraphqlOperationArgs) -> Value {
    args.args.get("data").cloned().into()
}

fn operation<const N: usize>(
    name: &str,
    output: &str,
    args: [(&str, &str); N],
) -> GraphqlOperation {
    let args = args.map(|(name, kind)| (name.into(), kind.into()));
    GraphqlOperation::new(name, output).args(args)
}

fn operations() -> GraphqlConfig {
    let echoed = [
        ("int", "Int"),
        ("float", "Float"),
        ("string", "String"),
        ("boolean", "Boolean"),
        ("id", "ID"),
        ("ids", "[ID]"),
        ("date", "DateTime"),
        ("mail", "EmailAddress"),
        ("json", "JSON"),
        ("object", "JSONObject"),
        ("color", "Color"),
        ("colors", "[Color!]"),
        ("shape", "Shape"),
        ("shapes", "[Shape]"),
        ("matrix", "[[Int]]"),
    ];
    let must = [("int", "Int!"), ("shape", "Shape!"), ("ints", "[Int!]")];
    let json = [("data", "JSON")];
    GraphqlConfig::new()
        .type_definitions(include_str!("../tests/payload/types.graphql"))
        .queries([
            operation("echo", "JSON", echoed).resolve(echo),
            operation("must", "JSON", must).resolve(echo),
            operation("everything", "Everything", json).resolve(data),
            operation("needed", "Everything!", json).resolve(data),
        ])
        .mutations([operation("change", "Everything", json).resolve(data)])
}

async fn answer(cms: &Cms, schema: &Schema, case: &Case) -> Value {
    let query = case.query.as_str();
    let errors = |errors: &[crate::error::GraphqlError]| -> Value {
        errors.iter().map(|error| error.to_json(query)).collect()
    };
    let document = match parse(query) {
        Ok(document) => document,
        Err(error) => return json!({ "errors": errors(&[error]) }),
    };
    let options = Options {
        max_complexity: cms.config.graphql.max_complexity,
        variables: &case.variables,
        is_introspection_blocked: false,
    };
    let found = validate(schema, &document, &options);
    if !found.is_empty() {
        return json!({ "errors": errors(&found) });
    }
    let Ok(operation) = find_operation(&document, case.operation.as_deref()) else {
        return json!({ "operation": null });
    };
    if case.answer.get("operation").is_some() {
        return json!({ "operation": operation.kind.as_str() });
    }
    let req = cms.request(RequestOptions::default());
    let outcome = execute(schema, &document, operation, &case.variables, req).await;
    let mut answer = Document::new();
    if !outcome.errors.is_empty() {
        answer.insert("errors".into(), errors(&outcome.errors));
    }
    if let Some(data) = outcome.data {
        answer.insert("data".into(), data);
    }
    answer.into()
}

fn floats(value: &Value) -> Value {
    match value {
        Value::Number(number) => number.as_f64().into(),
        Value::Array(items) => items.iter().map(floats).collect(),
        Value::Object(fields) => fields
            .iter()
            .map(|(name, value)| (name.clone(), floats(value)))
            .collect::<Document>()
            .into(),
        other => other.clone(),
    }
}

#[test]
fn queries_are_answered_like_in_payload() {
    let answers = match std::env::var("GRAPHQL_ANSWERS") {
        Ok(path) => std::fs::read_to_string(path).unwrap(),
        Err(_) => include_str!("../tests/payload/answers.jsonl").into(),
    };
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let config = include_str!("../tests/payload/config.json");
        let mut config: cargohold::Config = serde_json::from_str(config).unwrap();
        config.settings.secret = "secret".into();
        config.db = Memory.into();
        let cms = start(config.graphql(operations())).await.unwrap();
        let schema = Schema::from_config(&cms.config, IdType::Number, false);
        let schema = schema.map_err(|error| error.message).unwrap();
        let mut different = Vec::new();
        for line in answers.lines() {
            let case: Case = serde_json::from_str(line).unwrap();
            let answer = answer(&cms, &schema, &case).await;
            let is_crash =
                case.answer.get("crash").is_some() && answer.get("data").is_none_or(Value::is_null);
            if !is_crash && floats(&answer) != floats(&case.answer) {
                different.push(format!(
                    "{}\n    payload {}\n    here    {answer}",
                    case.query, case.answer
                ));
            }
        }
        assert!(
            different.is_empty(),
            "{} different answers:\n{}",
            different.len(),
            different.join("\n")
        );
    });
}
