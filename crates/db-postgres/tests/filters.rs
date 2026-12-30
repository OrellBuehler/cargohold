mod common;

use std::sync::{Arc, Mutex};

use cargohold::{
    Block, Cms, Collection, Config, Create, Document, Find, LocalApi, Localization, Value, Where,
    array, blocks, date,
    db::{DbContext, Execute},
    document, field, group, json, number, point, relationship, text,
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
            ("score", "not_in", "word", "set"),
            ("score", "in", "1,", "set"),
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

#[test]
fn stores_dates_as_node_reads_them() {
    with_database("dates", async |db| {
        let mut items = vec![];
        for (day, stored) in [
            ("-1", "2001-01-01T00:00:00.000Z"),
            ("2024-02", "2024-02-01T00:00:00.000Z"),
            ("2024-02-31", "2024-03-02T00:00:00.000Z"),
            ("2024-01-01T10:00:00+01:00", "2024-01-01T09:00:00.000Z"),
            (
                "Tue Mar 01 2022 10:00:00 GMT+0100 (CET)",
                "2022-03-01T09:00:00.000Z",
            ),
        ] {
            items.push(document! { "title": stored, "day": day });
        }
        let cms = cms(db, items).await;
        let args = Find::new("items").override_access(true);
        for doc in cms.find(args).await.unwrap().docs {
            assert_eq!(doc["day"], doc["title"]);
        }
    });
}

#[test]
fn takes_a_list_with_one_date_for_the_date() {
    with_database("date_lists", async |db| {
        let days = ["2024-01-01", "2025-01-01"];
        let items = days.map(|day| document! { "title": day, "day": day });
        let cms = cms(db, items).await;
        for (operator, value, expected) in [
            ("equals", json!(["2024-01-01"]), &days[..1]),
            ("not_equals", json!(["2024-01-01"]), &days[1..]),
            ("not_equals", json!(["_", "2024-01-01"]), &days[1..]),
            ("greater_than", json!(["2024-01-01"]), &days[1..]),
            ("less_than_equal", json!(["2024-01-01", "a"]), &days[..1]),
            ("less_than_equal", json!(["2024-01-01", "2025-01-01"]), &[]),
            ("equals", json!(["word"]), &[]),
        ] {
            let filter = json!({ "day": { operator: value } });
            assert_eq!(titles(&cms, filter.clone()).await, expected, "{filter}");
        }
    });
}

#[test]
fn compares_with_infinity() {
    with_database("infinity", async |db| {
        let items = [
            document! { "title": "set", "score": -1, "scores": [2.5] },
            document! { "title": "unset" },
        ];
        let cms = cms(db, items).await;
        for field in ["score", "scores"] {
            for (operator, value, is_found) in [
                ("less_than", "Infinity", true),
                ("less_than_equal", "1e999", true),
                ("greater_than", "-Infinity", true),
                ("greater_than_equal", "-1e999", true),
                ("greater_than", "Infinity", false),
                ("less_than", "-Infinity", false),
                ("equals", "Infinity", false),
                ("in", "Infinity", false),
            ] {
                let found = titles(&cms, json!({ field: { operator: value } })).await;
                let expected: &[&str] = if is_found { &["set"] } else { &[] };
                assert_eq!(found, expected, "{field} {operator} {value}");
            }
        }
    });
}

#[test]
fn refuses_shapes_that_are_no_geojson() {
    with_database("shapes", async |db| {
        let places = Collection::new("places")
            .versions(false)
            .field(point("place"));
        let cms = start_app(Config::new("secret", db).collection(places))
            .await
            .unwrap();
        let place = document! { "place": [1, 2] };
        let args = Create::new("places", place).override_access(true);
        cms.create(args).await.unwrap();
        let square = json!([[[0, 0], [0, 5], [5, 5], [5, 0], [0, 0]]]);
        let square = json!({ "type": "Polygon", "coordinates": square });
        for (shape, found) in [
            (square.clone(), Some(1)),
            (
                json!({ "type": "GeometryCollection", "geometries": [square] }),
                Some(1),
            ),
            (
                json!({ "type": "Point", "coordinates": ["1", "2"] }),
                Some(1),
            ),
            (json!({ "type": "Polygon", "coordinates": [] }), Some(0)),
            (json!({ "type": "Polygon", "coordinates": [[1, 2]] }), None),
            (json!({ "type": "Point", "coordinates": [1] }), None),
            (json!({ "type": "Circle", "coordinates": [1, 2] }), None),
            (json!({ "type": "GeometryCollection" }), None),
            (json!([21, 39]), None),
            (json!("text"), None),
            (Value::Null, None),
        ] {
            for operator in ["within", "intersects"] {
                let filter = Where::from(json!({ "place": { operator: shape.clone() } }));
                let args = Find::new("places").filter(filter).override_access(true);
                let result = cms.find(args).await;
                match (result, found) {
                    (Ok(page), Some(found)) => assert_eq!(page.docs.len(), found, "{shape}"),
                    (Err(error), None) => assert_eq!(error.status, 400, "{shape}"),
                    (result, _) => panic!("{shape}: {result:?}"),
                }
            }
        }
    });
}

#[test]
fn sorts_by_json_as_a_whole() {
    with_database("json_sort", async |db| {
        let items = Collection::new("items")
            .versions(false)
            .field(text("title"))
            .field(json("data"))
            .field(array("rows").field(json("data")));
        let cms = start_app(Config::new("secret", db).collection(items))
            .await
            .unwrap();
        for (title, data) in [("b", 2), ("c", 3), ("a", 1)] {
            let data = json!({ "rank": data });
            let item = document! { "title": title, "data": data, "rows": [{ "data": data }] };
            let args = Create::new("items", item).override_access(true);
            cms.create(args).await.unwrap();
        }
        for sort in ["data", "data.rank", "data.nope", "rows.data.rank"] {
            let args = Find::new("items").sort(sort).override_access(true);
            let page = cms.find(args).await.unwrap();
            let titles: Vec<_> = page.docs.iter().map(|doc| doc["title"].clone()).collect();
            assert_eq!(titles, ["a", "b", "c"], "{sort}");
        }
    });
}

#[test]
fn asks_only_blocks_that_have_the_path() {
    with_database("block_paths", async |db| {
        let plain = Block::new("plain").field(text("content"));
        let nested = Block::new("nested").field(group("content").field(text("text")));
        let items = Collection::new("items")
            .versions(false)
            .field(text("title"))
            .field(blocks("layout").block(plain).block(nested));
        let cms = start_app(Config::new("secret", db).collection(items))
            .await
            .unwrap();
        for (title, block) in [
            ("plain", json!({ "blockType": "plain", "content": "b" })),
            (
                "nested",
                json!({ "blockType": "nested", "content": { "text": "b" } }),
            ),
        ] {
            let item = document! { "title": title, "layout": [block] };
            let args = Create::new("items", item).override_access(true);
            cms.create(args).await.unwrap();
        }
        for (path, expected) in [
            ("layout.content", "plain"),
            ("layout.content.text", "nested"),
        ] {
            for filter in [json!({ "greater_than": "a" }), json!({ "exists": true })] {
                let found = titles(&cms, json!({ path: filter })).await;
                assert_eq!(found, [expected], "{path}");
            }
        }
    });
}

#[test]
fn finds_rows_by_their_position() {
    with_database("positions", async |db| {
        let rows = array("rows").field(number("_order"));
        let layout = blocks("layout").block(Block::new("step").field(number("_order")));
        let items = Collection::new("items")
            .versions(false)
            .field(text("title"))
            .field(rows)
            .field(layout);
        let cms = start_app(Config::new("secret", db).collection(items))
            .await
            .unwrap();
        for count in 0..3 {
            let rows = vec![json!({ "blockType": "step", "_order": 9 }); count];
            let item = document! { "title": count.to_string(), "rows": rows, "layout": rows };
            let args = Create::new("items", item).override_access(true);
            cms.create(args).await.unwrap();
        }
        for path in ["rows._order", "layout._order"] {
            let found = titles(&cms, json!({ path: { "equals": 1 } })).await;
            assert_eq!(found, ["1", "2"], "{path}");
            let found = titles(&cms, json!({ path: { "greater_than": 1 } })).await;
            assert_eq!(found, ["2"], "{path}");
            let found = titles(&cms, json!({ path: { "exists": false } })).await;
            assert_eq!(found, ["0"], "{path}");
        }
    });
}

#[test]
fn asks_every_type_of_block() {
    with_database("every_block", async |db| {
        let quote = || Block::new("quote").field(text("heading"));
        let grid = Block::new("grid")
            .field(text("heading"))
            .field(blocks("cells").block(Block::new("plain").field(text("note"))));
        let grid = grid.field(blocks("rows").block(quote()));
        let items = Collection::new("items")
            .versions(false)
            .field(text("title"))
            .field(blocks("layout").block(quote()).block(grid))
            .field(blocks("footer").block(quote()));
        let config = Config::new("secret", db).collection(items);
        let cms = start_app(config).await.unwrap();
        for item in [
            document! { "title": "quote", "layout": [{ "blockType": "quote", "heading": "a" }] },
            document! {
                "title": "grid",
                "layout": [{
                    "blockType": "grid",
                    "heading": "a",
                    "rows": [{ "blockType": "quote", "heading": "b" }],
                }],
            },
            document! {
                "title": "both",
                "layout": [
                    { "blockType": "quote", "heading": "b" },
                    { "blockType": "grid", "cells": [{ "blockType": "plain", "note": "a" }] },
                ],
            },
            document! { "title": "footer", "footer": [{ "blockType": "quote", "heading": "a" }] },
        ] {
            let args = Create::new("items", item).override_access(true);
            cms.create(args).await.unwrap();
        }
        for (path, operator, value, expected) in [
            ("heading", "equals", json!("a"), &["quote", "grid"][..]),
            ("heading", "not_equals", json!("a"), &["both", "footer"]),
            (
                "heading",
                "not_equals",
                json!(null),
                &["quote", "grid", "both"],
            ),
            ("heading", "in", json!("a,b"), &["quote", "grid", "both"]),
            (
                "heading",
                "not_in",
                json!(["b"]),
                &["quote", "grid", "footer"],
            ),
            (
                "heading",
                "not_like",
                json!("B"),
                &["quote", "grid", "footer"],
            ),
            (
                "heading",
                "exists",
                json!("true"),
                &["quote", "grid", "both"],
            ),
            ("heading", "exists", json!("false"), &["footer"]),
            ("id", "exists", json!(true), &["quote", "grid", "both"]),
            ("id", "exists", json!(false), &["footer"]),
            (
                "blockType",
                "exists",
                json!("true"),
                &["quote", "grid", "both"],
            ),
            ("blockType", "exists", json!(false), &["footer"]),
            (
                "blockType",
                "not_equals",
                json!("quote"),
                &["grid", "footer"],
            ),
            ("rows.blockType", "exists", json!(true), &["grid"]),
            ("cells.blockType", "exists", json!(true), &["both"]),
            (
                "cells.blockType",
                "exists",
                json!("false"),
                &["quote", "grid", "footer"],
            ),
            ("rows.heading", "equals", json!("b"), &["grid"]),
            ("cells.note", "equals", json!("a"), &["both"]),
        ] {
            let filter = json!({ format!("layout.{path}"): { operator: value } });
            let found = titles(&cms, filter.clone()).await;
            assert_eq!(found, expected, "{filter}");
        }
    });
}

#[test]
fn finds_blocks_inside_translated_blocks() {
    with_database("translated_blocks", async |db| {
        let words = || Block::new("text").field(text("body"));
        let image = Block::new("image").field(text("alt"));
        let columns = blocks("columns").block(words()).block(image);
        let content = blocks("content")
            .block(words())
            .block(Block::new("gallery").field(number("columns")))
            .block(Block::new("grid").field(columns));
        let items = Collection::new("items")
            .versions(false)
            .field(text("title"))
            .field(content.localized());
        let config = Config::new("secret", db)
            .localization(Localization::new(["en", "de"].map(Into::into), "en"))
            .collection(items);
        let cms = start_app(config).await.unwrap();
        let grid = |slug: &str| json!({ "blockType": "grid", "columns": [{ "blockType": slug }] });
        let gallery = json!({ "blockType": "gallery", "columns": 3 });
        for (title, locale, content) in [
            ("text", "en", json!([{ "blockType": "text" }, grid("text")])),
            ("image", "en", json!([gallery, grid("image")])),
            ("gallery", "en", json!([gallery])),
            (
                "empty",
                "en",
                json!([{ "blockType": "grid", "columns": [] }]),
            ),
            ("german", "de", json!([grid("text")])),
            ("none", "en", json!(null)),
        ] {
            let item = document! { "title": title, "content": content };
            let args = Create::new("items", item);
            let args = args.locale(locale).override_access(true);
            cms.create(args).await.unwrap();
        }
        for (path, operator, value, expected) in [
            (
                "columns.blockType",
                "exists",
                json!("true"),
                &["text", "image"][..],
            ),
            (
                "columns.blockType",
                "exists",
                json!(false),
                &["gallery", "empty", "german", "none"],
            ),
            ("columns.blockType", "equals", json!("text"), &["text"]),
            (
                "blockType",
                "exists",
                json!(true),
                &["text", "image", "gallery", "empty"],
            ),
            ("blockType", "exists", json!("false"), &["german", "none"]),
            (
                "blockType",
                "not_equals",
                json!("grid"),
                &["gallery", "german", "none"],
            ),
        ] {
            let filter = json!({ format!("content.{path}"): { operator: value } });
            let found = titles(&cms, filter.clone()).await;
            assert_eq!(found, expected, "{filter}");
        }
    });
}

#[test]
fn takes_any_text_inside_json() {
    with_database("text_in_json", async |db| {
        let items = Collection::new("items")
            .versions(false)
            .field(text("title"))
            .field(json("data"));
        let cms = start_app(Config::new("secret", db).collection(items))
            .await
            .unwrap();
        let texts = [
            "a[b", "a(b", "*", "a.b", "aab", "a+b", "\\", "\\u0000", "\"", "'", "%", "(?i)x",
            "a\nb", "Ä😀",
        ];
        for text in texts {
            let item = document! { "title": text, "data": { "text": text } };
            let args = Create::new("items", item).override_access(true);
            cms.create(args).await.unwrap();
        }
        for text in texts {
            let (with, without): (Vec<&str>, Vec<&str>) =
                texts.iter().partition(|other| other.contains(text));
            for (operator, expected) in [
                ("like", &with[..]),
                ("contains", &with[..]),
                ("not_like", &without[..10]),
                ("equals", &[text]),
                ("in", &[text]),
            ] {
                let found = titles(&cms, json!({ "data.text": { operator: text } })).await;
                assert_eq!(found, expected, "{operator} {text}");
            }
        }
        for operator in ["like", "not_like", "contains", "equals", "not_in"] {
            let filter = json!({ "data.text": { operator: "a\0b" } });
            let filter: Where = serde_json::from_value(filter).unwrap();
            let args = Find::new("items").filter(filter).override_access(true);
            let message = cms.find(args).await.unwrap_err().to_string();
            assert!(message.contains("is not allowed"), "{message}");
        }
    });
}

#[test]
fn refuses_places_inside_json() {
    with_database("places_in_json", async |db| {
        let items = Collection::new("items").versions(false).field(json("data"));
        let config = Config::new("secret", db).collection(items);
        let cms = start_app(config).await.unwrap();
        for operator in ["near", "within", "intersects"] {
            let filter = json!({ "data.place": { operator: "1,2,3" } });
            let filter: Where = serde_json::from_value(filter).unwrap();
            let args = Find::new("items").filter(filter).override_access(true);
            let message = cms.find(args).await.unwrap_err().to_string();
            assert!(message.contains("data.place"), "{message}");
        }
    });
}

#[test]
fn takes_no_id_of_a_group_for_the_id_of_the_document() {
    with_database("id_of_a_group", async |db| {
        let cms = cms(
            db,
            [
                document! { "title": "first" },
                document! { "title": "last" },
            ],
        )
        .await;
        let found = |path: &str| {
            let args = Find::new("items").filter(field(path).exists(true));
            cms.find(args.override_access(true))
        };
        assert_eq!(found("id").await.unwrap().docs.len(), 2);
        assert!(found("group.id").await.is_err());
        let args = Find::new("items")
            .sort("-group.id,id")
            .override_access(true);
        assert_eq!(cms.find(args).await.unwrap().docs[0]["title"], "first");
    });
}

#[test]
fn numbers_pages_like_payload() {
    with_database("page_numbers", async |db| {
        let items = (0..5).map(|_| document! {});
        let cms = cms(db, items).await;
        let joined = || field("words").exists(false);
        for (limit, page, filter, found, numbers) in [
            (2, 9, Where::default(), 0, [5, 3, 9, 17]),
            (2, 9, joined(), 0, [0, 0, 1, 0]),
            (-1, 1, Where::default(), 5, [5, -5, 1, 1]),
            (-1, -1, Where::default(), 3, [5, -5, -1, 3]),
            (-1, 1, joined(), 5, [5, 1, 1, 1]),
        ] {
            let args = Find::new("items").filter(filter).limit(limit).page(page);
            let page = cms.find(args.override_access(true)).await.unwrap();
            let info = &page.info;
            let actual = [
                info.total_docs,
                info.total_pages,
                info.page,
                info.paging_counter,
            ];
            assert_eq!((page.docs.len(), actual), (found, numbers), "{limit}");
        }
    });
}
