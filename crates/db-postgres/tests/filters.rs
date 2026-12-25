mod common;

use std::sync::{Arc, Mutex};

use cargohold::{
    Block, Cms, Collection, Config, Create, Document, Find, LocalApi, Localization, Value, Where,
    array, blocks, date,
    db::{DbContext, Execute},
    document, field, group, json, number, relationship, text,
};
use cargohold_contracts::Operator;
use cargohold_db_postgres::{IdColumn, Operand, OperatorHandler, Postgres, Sql, postgres_unaccent};
use common::{start_app, with_database};

fn config(db: Postgres) -> Config {
    let items = Collection::new("items")
        .versions(false)
        .field(text("title"))
        .field(text("words").has_many(true))
        .field(number("score"))
        .field(number("scores").has_many(true))
        .field(date("day"))
        .field(text("translated").localized())
        .field(group("group").field(text("inner")))
        .field(array("rows").field(text("inner")))
        .field(blocks("blocks").block(Block::new("note").field(text("inner"))))
        .field(relationship("tag", "tags"));
    let tags = Collection::new("tags").versions(false).field(text("id"));
    Config::new("secret", db)
        .localization(Localization::new(["en", "de"].map(Into::into), "en"))
        .collection(items)
        .collection(tags)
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
    for id in [IdColumn::Uuid, IdColumn::UuidV7] {
        with_database("accents", async |db| {
            let db = db
                .id_type(id)
                .extension("unaccent")
                .operator_handler(postgres_unaccent());
            let items = [
                document! {
                    "title": "Ácido fórmico",
                    "words": ["Ñu"],
                    "score": 12,
                    "scores": [12],
                    "translated": "Größe",
                    "group": { "inner": "Çelik" },
                    "rows": [{ "inner": "Élan" }],
                    "blocks": [{ "blockType": "note", "inner": "Übung" }],
                },
                document! { "title": "Apple" },
            ];
            let cms = cms(db, items).await;
            for tag in ["café", "tea"] {
                let args = Create::new("tags", document! { "id": tag });
                cms.create(args.override_access(true)).await.unwrap();
            }
            for filter in [
                json!({ "title": { "contains": "acido" } }),
                json!({ "title": { "like": "FORMICO acido" } }),
                json!({ "title": { "not_like": "äpple" } }),
                json!({ "words": { "contains": "nu" } }),
                json!({ "scores": { "contains": "2" } }),
                json!({ "score": { "equals": 12 } }),
                json!({ "translated": { "contains": "grosse" } }),
                json!({ "group.inner": { "contains": "celik" } }),
                json!({ "rows.inner": { "like": "elan" } }),
                json!({ "blocks.inner": { "contains": "ubung" } }),
            ] {
                let found = titles(&cms, filter.clone()).await;
                assert_eq!(found, ["Ácido fórmico"], "{filter}");
            }
            for (filter, count) in [
                (json!({ "title": { "equals": "acido formico" } }), 0),
                (json!({ "title": { "not_equals": null } }), 2),
                (json!({ "tag": { "equals": null } }), 2),
                (json!({ "tag": { "contains": "cafe" } }), 0),
            ] {
                assert_eq!(titles(&cms, filter.clone()).await.len(), count, "{filter}");
            }
            let tags = Find::new("tags").filter(field("id").like("cafe"));
            let tags = cms.find(tags.override_access(true)).await.unwrap();
            assert_eq!(tags.docs[0]["id"], "café");
            let id = "0b91a0f0-6f0b-4bb8-9d5c-0a5d8b0f8a11";
            for operator in ["like", "not_like"] {
                let found = titles(&cms, json!({ "id": { operator: id } })).await;
                assert_eq!(found.len(), if operator == "like" { 0 } else { 2 });
            }
        });
    }
}

#[test]
fn accents_count_without_a_handler() {
    with_database("no_handler", async |db| {
        let cms = cms(db, [document! { "title": "Ácido" }]).await;
        for (word, count) in [("acido", 0), ("ácido", 1)] {
            let found = titles(&cms, json!({ "title": { "contains": word } })).await;
            assert_eq!(found.len(), count, "{word}");
        }
    });
}

#[test]
fn names_the_missing_extension() {
    with_database("missing_extension", async |db| {
        let setup = start_app(config(db.clone())).await.unwrap();
        let config = || config(db.clone().operator_handler(postgres_unaccent()));
        let message = start_app(config()).await.err().unwrap().to_string();
        assert!(message.contains("\"postgres-unaccent\""), "{message}");
        assert!(message.contains("\"unaccent\""), "{message}");
        let install = Execute::new("create extension unaccent");
        let ctx = DbContext::default();
        setup.db.execute(&ctx, install).await.unwrap();
        assert!(start_app(config()).await.is_ok());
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
