use std::sync::{Arc, Mutex};

use cargohold::{
    Cms, Collection, Config, Create, Document, Find, LocalApi, Start, Value, Where, date,
    db::PushSchema, document, json, number, postgres, start_with, text,
};
use cargohold_contracts::Operator;
use cargohold_db_postgres::{IdColumn, Operand, OperatorHandler, Postgres, Sql, postgres_unaccent};
use tokio_postgres::NoTls;

fn with_database<F: Future<Output = ()>>(name: &str, test: impl FnOnce(Postgres) -> F) {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL points to a Postgres server");
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (client, connection) = tokio_postgres::connect(&url, NoTls).await.unwrap();
        tokio::spawn(connection);
        let database = format!("cargohold_filters_{name}");
        for statement in ["drop database if exists", "create database"] {
            let statement = format!("{statement} {database}");
            client.batch_execute(&statement).await.unwrap();
        }
        let (server, _) = url.rsplit_once('/').unwrap();
        test(postgres(format!("{server}/{database}"))).await;
        let statement = format!("drop database {database} with (force)");
        client.batch_execute(&statement).await.unwrap();
    });
}

async fn start_app(config: Config) -> cargohold::Result<Cms> {
    start_with(config, Start::Development(PushSchema::default())).await
}

fn config(db: Postgres) -> Config {
    let items = Collection::new("items")
        .versions(false)
        .field(text("title"))
        .field(text("words").has_many(true))
        .field(number("score"))
        .field(number("scores").has_many(true))
        .field(date("day"));
    Config::new("secret", db).collection(items)
}

async fn cms(db: Postgres, items: impl IntoIterator<Item = Document>) -> Cms {
    let cms = start_app(config(db)).await.unwrap();
    for item in items {
        let args = Create::new("items", item).override_access(true);
        cms.create(args).await.unwrap();
    }
    cms
}

async fn titles(cms: &Cms, filter: Value) -> Vec<Value> {
    let filter: Where = serde_json::from_value(filter).unwrap();
    let args = Find::new("items")
        .filter(filter)
        .sort("id")
        .override_access(true);
    let page = cms.find(args).await.unwrap();
    page.docs
        .into_iter()
        .map(|mut doc| doc["title"].take())
        .collect()
}

#[test]
fn ignores_accents() {
    with_database("accents", async |db| {
        let db = db
            .id_type(IdColumn::Uuid)
            .extension("unaccent")
            .operator_handler(postgres_unaccent());
        let items = [
            document! { "title": "Ácido", "words": ["Ñu"], "scores": [12] },
            document! { "title": "Apple" },
        ];
        let cms = cms(db, items).await;
        for filter in [
            json!({ "title": { "contains": "acido" } }),
            json!({ "title": { "like": "ACIDO" } }),
            json!({ "title": { "not_like": "äpple" } }),
            json!({ "words": { "contains": "nu" } }),
            json!({ "scores": { "contains": "2" } }),
        ] {
            assert_eq!(titles(&cms, filter.clone()).await, ["Ácido"], "{filter}");
        }
        let id = "0b91a0f0-6f0b-4bb8-9d5c-0a5d8b0f8a11";
        for operator in ["like", "not_like"] {
            let found = titles(&cms, json!({ "id": { operator: id } })).await;
            assert_eq!(found.len(), if operator == "like" { 0 } else { 2 });
        }
    });
}

#[test]
fn names_the_missing_extension() {
    with_database("missing_extension", async |db| {
        let error = start_app(config(db.operator_handler(postgres_unaccent()))).await;
        let message = error.err().unwrap().to_string();
        assert!(message.contains("\"postgres-unaccent\""), "{message}");
        assert!(message.contains("\"unaccent\""), "{message}");
    });
}

#[test]
fn refuses_two_replacements_of_an_operator() {
    with_database("two_replacements", async |db| {
        let handler =
            |name: &str| OperatorHandler::replace(name, [Operator::Contains], |_| "true".into());
        let db = db
            .operator_handler(handler("first"))
            .operator_handler(handler("second").field_types(["text"]));
        let message = start_app(config(db)).await.err().unwrap().to_string();
        for name in ["first", "second", "contains"] {
            assert!(message.contains(name), "{message}");
        }
    });
}

#[test]
fn replaces_comparisons() {
    with_database("replaces_comparisons", async |db| {
        let seen = Arc::new(Mutex::new(Value::Null));
        let contains = {
            let seen = seen.clone();
            OperatorHandler::replace("contains", [Operator::Contains], move |comparison| {
                if let Operand::Value(value) = &comparison.value {
                    *seen.lock().unwrap() = value.clone();
                }
                let mut sql = comparison.column.clone();
                sql.push(" like ").append(comparison.value.clone().sql());
                sql
            })
        };
        let differs =
            OperatorHandler::replace("differs", [Operator::NotEquals], |_| Sql::from("false"));
        let db = db.operator_handler(contains).operator_handler(differs);
        let items = [
            document! { "title": "Hello world" },
            document! { "score": 1 },
        ];
        let cms = cms(db, items).await;

        let found = titles(&cms, json!({ "title": { "contains": "Hello" } })).await;
        assert_eq!(found, ["Hello world"]);
        assert_eq!(*seen.lock().unwrap(), "%Hello%");
        let found = titles(&cms, json!({ "title": { "not_equals": "other" } })).await;
        assert_eq!(found, [Value::Null]);
    });
}

#[test]
fn compares_with_words_that_are_no_numbers_or_dates() {
    with_database("words", async |db| {
        let items = [
            document! { "title": "set", "score": 1, "day": "2026-01-01T00:00:00.000Z" },
            document! { "title": "unset" },
        ];
        let cms = cms(db, items).await;
        for (field, operator, value, expected) in [
            ("score", "equals", "null", "unset"),
            ("score", "equals", "word", "unset"),
            ("score", "not_equals", "null", "set"),
            ("day", "equals", "null", "unset"),
            ("day", "not_equals", "null", "set"),
            ("day", "not_equals", "word", "unset"),
        ] {
            let found = titles(&cms, json!({ field: { operator: value } })).await;
            assert_eq!(found, [expected], "{field} {operator} {value}");
        }
        assert!(
            titles(&cms, json!({ "day": { "equals": "word" } }))
                .await
                .is_empty()
        );
    });
}
