mod common;

use cargohold::{
    Block, Cms, Collection, CompoundIndex, Config, Error, Join, Joins, Localization, Req,
    RequestOptions, Sort, Value, Where, array, blocks, checkbox,
    db::{
        Create, DbContext, DeleteMany, DropDatabase, Execute, ExecuteScript, Find, FindOne, Reset,
        UpdateMany, UpdateOne,
    },
    document, field, group, join, json, number, point, relationship, text,
};
use cargohold_db_mongodb::{MongoDb, is_write_conflict, mongodb, options::Collation};
use common::{create, indexes, insert, start, stored, with_database, with_url};
use mongodb::bson::{Bson, Document, doc, oid::ObjectId};

fn config(db: MongoDb) -> Config {
    Config::new("secret", db)
        .collection(
            Collection::new("categories")
                .versions(false)
                .field(text("title"))
                .field(join("posts", "posts", "category")),
        )
        .collection(
            Collection::new("posts")
                .versions(false)
                .field(text("title").unique())
                .field(number("rank"))
                .field(relationship("category", "categories")),
        )
}

async fn inside(cms: &Cms) -> DbContext {
    DbContext {
        transaction: cms.db.begin_transaction().await.unwrap(),
        ..DbContext::default()
    }
}

async fn titles(cms: &Cms, ctx: &DbContext, find: Find) -> Vec<Value> {
    let found = cms.db.find(ctx, find).await.unwrap();
    let titles = found.docs.iter().map(|doc| doc["title"].clone());
    titles.collect()
}

#[tokio::test]
async fn documents_are_stored_like_mongoose_does() {
    with_database("shape", async |db, database| {
        let cms = start(config(db)).await;
        let ctx = DbContext::default();
        let category = create(&cms, &ctx, "categories", document! { "title": "One" }).await;
        let post = document! { "category": category["id"].clone(), "title": "First", "rank": 2 };
        create(&cms, &ctx, "posts", post).await;
        let post = stored(&database, "posts").await.remove(0);
        let keys: Vec<_> = post.keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "_id",
                "createdAt",
                "updatedAt",
                "title",
                "rank",
                "category",
                "__v"
            ]
        );
        assert!(matches!(post["_id"], Bson::ObjectId(_)));
        assert!(matches!(post["createdAt"], Bson::DateTime(_)));
        assert_eq!(post["__v"], Bson::Int32(0));
        assert_eq!(post["rank"], Bson::Int32(2));
        let category = ObjectId::parse_str(category["id"].as_str().unwrap()).unwrap();
        assert_eq!(post["category"], Bson::ObjectId(category));
        let duplicate = Create::new("posts", document! { "title": "First" });
        let error = cms.db.create(&ctx, duplicate).await.unwrap_err();
        assert_eq!(json!(error.data)["errors"][0]["path"], "title");
        cms.db.disconnect().await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn transactions_are_saved_as_a_whole_or_not_at_all() {
    with_database("transactions", async |db, database| {
        let cms = start(config(db)).await;
        let outside = DbContext::default();
        for (title, commits) in [("lost", false), ("kept", true)] {
            let ctx = inside(&cms).await;
            create(&cms, &ctx, "posts", document! { "title": title, "rank": 1 }).await;
            let update = UpdateMany::new("posts", document! { "rank": 2 });
            let update = update.filter(field("title").equals(title));
            cms.db.update_many(&ctx, update).await.unwrap();
            assert_eq!(titles(&cms, &ctx, Find::new("posts")).await, [title]);
            assert!(titles(&cms, &outside, Find::new("posts")).await.is_empty());
            let read = r#"{ "find": "posts", "filter": { "rank": { "$gt": 1 } } }"#;
            for (ctx, count) in [(&ctx, 1), (&outside, 0)] {
                let found = cms.db.execute(ctx, Execute::new(read)).await.unwrap();
                assert_eq!(found.len(), count);
            }
            let id = ctx.transaction.unwrap();
            if commits {
                cms.db.commit_transaction(&id).await.unwrap();
            } else {
                cms.db.rollback_transaction(&id).await.unwrap();
            }
            assert_eq!(stored(&database, "posts").await.len(), usize::from(commits));
        }
        let ctx = inside(&cms).await;
        let delete = DeleteMany::new("posts").filter(field("title").equals("kept"));
        cms.db.delete_many(&ctx, delete).await.unwrap();
        cms.db.abandon_transaction(&ctx.transaction.unwrap());
        let update = UpdateOne::new("posts", document! { "rank": 3 });
        let update = update.filter(field("title").equals("kept"));
        let updated = cms.db.update_one(&outside, update).await.unwrap();
        assert_eq!(updated.unwrap()["rank"], 3);
    })
    .await;
}

#[tokio::test]
async fn the_second_of_two_transactions_reports_a_conflict() {
    with_database("conflicts", async |db, _| {
        let cms = start(config(db)).await;
        create(
            &cms,
            &DbContext::default(),
            "posts",
            document! { "title": "One" },
        )
        .await;
        let update = || UpdateOne::new("posts", document! { "rank": 1 });
        let (first, second) = (inside(&cms).await, inside(&cms).await);
        assert_ne!(first.transaction, second.transaction);
        cms.db.update_one(&first, update()).await.unwrap();
        let error = cms.db.update_one(&second, update()).await.unwrap_err();
        assert!(is_write_conflict(&error), "{error}");
        for ctx in [first, second] {
            let id = ctx.transaction.unwrap();
            cms.db.rollback_transaction(&id).await.unwrap();
            let next = inside(&cms).await.transaction.unwrap();
            assert_ne!(next, id);
            cms.db.rollback_transaction(&next).await.unwrap();
        }
    })
    .await;
}

#[tokio::test]
async fn needs_a_replica_set_for_transactions() {
    with_url("no_transactions", async |url, _| {
        let without = url.replace("replicaSet=rs0", "retryWrites=true");
        for db in [mongodb(without), mongodb(url).transactions(false)] {
            let cms = start(config(db)).await;
            assert!(cms.db.begin_transaction().await.unwrap().is_none());
        }
    })
    .await;
}

#[tokio::test]
async fn reports_commands_that_cannot_run() {
    with_database("commands", async |db, _| {
        let cms = start(config(db)).await;
        let ctx = DbContext::default();
        for (command, problem) in [
            ("select 1", "A MongoDB command is a JSON object"),
            (r#"{ "nope": 1 }"#, "no such command"),
        ] {
            let error = cms
                .db
                .execute(&ctx, Execute::new(command))
                .await
                .unwrap_err();
            assert!(error.to_string().contains(problem), "{error}");
        }
        let script = ExecuteScript::new("select 1");
        assert!(cms.db.execute_script(&ctx, script).await.is_err());
    })
    .await;
    let nowhere = "mongodb://127.0.0.1:1/none?serverSelectionTimeoutMS=100";
    let started = cargohold::start_with(config(mongodb(nowhere)), cargohold::Start::Command).await;
    let error: Error = started.err().unwrap();
    assert!(
        error.to_string().contains("cannot connect to MongoDB"),
        "{error}"
    );
}

#[tokio::test]
async fn an_emptied_database_keeps_its_indexes() {
    with_database("empty", async |db, database| {
        for clears in [false, true] {
            let cms = start(config(db.clone().clear_instead_of_drop(clears))).await;
            let ctx = DbContext::default();
            let expected = indexes(&database, "posts").await;
            assert!(expected.contains(&"title_1".into()), "{expected:?}");
            for is_dropped in [false, true] {
                create(&cms, &ctx, "posts", document! { "title": "One" }).await;
                insert(&database, "own", vec![doc! { "a": 1 }]).await;
                match is_dropped {
                    true => cms.db.drop_database(&ctx, DropDatabase).await.unwrap(),
                    false => cms.db.reset(&ctx, Reset).await.unwrap(),
                }
                assert!(stored(&database, "posts").await.is_empty());
                assert!(stored(&database, "own").await.is_empty());
                assert_eq!(indexes(&database, "posts").await, expected);
            }
        }
    })
    .await;
}

#[tokio::test]
async fn other_servers_give_the_same_answers() {
    with_database("servers", async |db, database| {
        let mut answers = Vec::new();
        for db in [
            db.clone(),
            db.clone().for_document_db(),
            db.clone().for_cosmos_db(),
            db.clone().for_firestore(),
        ] {
            let cms = start(config(db)).await;
            let ctx = DbContext::default();
            for title in ["One", "Two"] {
                let category = create(&cms, &ctx, "categories", document! { "title": title }).await;
                for rank in 0..12 {
                    let post = document! {
                        "category": category["id"].clone(),
                        "title": format!("{title} {rank:02}"),
                        "rank": rank,
                    };
                    create(&cms, &ctx, "posts", post).await;
                }
            }
            let mut find = Find::new("categories").sort(Sort::from("title"));
            let counted = Join {
                count: true,
                sort: Some(Sort::from("-rank")),
                ..Join::default()
            };
            find.joins = Some(Joins::Paths([("posts".into(), Some(counted))].into()));
            let found = cms.db.find(&ctx, find).await.unwrap();
            let mut answer = Vec::new();
            for category in &found.docs {
                let posts = category["posts"]["docs"].as_array().unwrap();
                let mut titles = Vec::new();
                for post in posts {
                    let find = FindOne::new("posts").filter(field("id").equals(post.clone()));
                    let post = cms.db.find_one(&ctx, find).await.unwrap();
                    titles.push(post.unwrap()["title"].clone());
                }
                answer.push(json!([
                    category["title"],
                    titles,
                    category["posts"]["hasNextPage"]
                ]));
            }
            answers.push(answer);
            cms.db.reset(&ctx, Reset).await.unwrap();
        }
        assert_eq!(answers[0].len(), 2);
        assert_eq!(answers[0][0][1].as_array().unwrap().len(), 10);
        assert!(
            answers.iter().all(|answer| answer == &answers[0]),
            "{answers:?}"
        );
        assert!(stored(&database, "posts").await.is_empty());
    })
    .await;
}

#[tokio::test]
async fn numbers_become_ids_in_firestore() {
    with_database("numbers", async |db, database| {
        let numbered = |slug: &str| Collection::new(slug).versions(false).field(number("id"));
        let config = Config::new("secret", db.for_firestore())
            .collection(numbered("authors").field(text("name")))
            .collection(Collection::new("posts").field(relationship("author", "authors")));
        let cms = start(config).await;
        let ctx = DbContext::default();
        create(&cms, &ctx, "authors", document! { "id": 7, "name": "One" }).await;
        let post = create(&cms, &ctx, "posts", document! { "author": 7 }).await;
        assert_eq!(post["author"], 7);
        assert_eq!(stored(&database, "authors").await[0]["_id"], Bson::Int64(7));
        assert_eq!(
            stored(&database, "posts").await[0]["author"],
            Bson::Int64(7)
        );
        let find = Find::new("posts").filter(field("author").equals(7));
        assert_eq!(cms.db.find(&ctx, find).await.unwrap().docs.len(), 1);
    })
    .await;
}

#[tokio::test]
async fn options_change_names_ids_and_order() {
    with_database("options", async |db, database| {
        let own = "65f0000000000000000000aa";
        let words = || Config::new("secret", db.clone()).collection(Collection::new("word"));
        start(words()).await;
        let names = database.list_collection_names().await.unwrap();
        assert!(names.contains(&"words".into()), "{names:?}");
        let german = Collation::builder().locale("de").strength(None).build();
        let db = db
            .clone()
            .auto_pluralization(false)
            .allow_additional_keys(true)
            .allow_id_on_create(true)
            .collation(german);
        let word = Collection::new("word").versions(false).field(text("title"));
        let cms = start(Config::new("secret", db).collection(word)).await;
        let ctx = DbContext::default();
        let word = document! { "id": own, "title": "Zebra", "extra": { "a": [1] } };
        assert_eq!(create(&cms, &ctx, "word", word).await["id"], own);
        for title in ["apfel", "Birne", "Äther"] {
            create(&cms, &ctx, "word", document! { "title": title }).await;
        }
        let word: Vec<Document> = stored(&database, "word").await;
        let zebra = word
            .iter()
            .find(|word| word["title"] == "Zebra".into())
            .unwrap();
        assert_eq!(
            zebra["_id"],
            Bson::ObjectId(ObjectId::parse_str(own).unwrap())
        );
        assert!(!zebra.contains_key("extra"));
        let extra = doc! { "title": "Zucker", "extra": { "a": [1] } };
        insert(&database, "word", vec![extra]).await;
        let find = FindOne::new("word").filter(field("title").equals("Zucker"));
        let found = cms.db.find_one(&ctx, find).await.unwrap().unwrap();
        assert_eq!(found["extra"], json!({ "a": [1] }));
        let sorted = titles(&cms, &ctx, Find::new("word").sort(Sort::from("title"))).await;
        assert_eq!(sorted, ["apfel", "Äther", "Birne", "Zebra", "Zucker"]);
    })
    .await;
}

#[tokio::test]
async fn unique_indexes_skip_documents_without_a_required_field() {
    with_database("partial", async |db, database| {
        let index = CompoundIndex::new()
            .fields(["tenant", "slug"])
            .require_exists(["slug"])
            .unique(true);
        let posts = Collection::new("posts")
            .field(text("tenant"))
            .field(text("slug").localized())
            .index(index);
        let config = Config::new("secret", db)
            .localization(Localization::new(["en".into(), "de".into()], "en"))
            .collection(posts);
        let cms = start(config).await;
        for (collection, prefix) in [("posts", ""), ("_posts_versions", "version.")] {
            let collection = database.collection::<Document>(collection);
            let mut found = collection.list_indexes().await.unwrap();
            let mut partial = Vec::new();
            while found.advance().await.unwrap() {
                let index = found.deserialize_current().unwrap();
                let options = index.options.unwrap();
                if let Some(filter) = options.partial_filter_expression {
                    partial.push((index.keys, filter, options.unique));
                }
            }
            let expected = ["en", "de"].map(|locale| {
                let slug = format!("{prefix}slug.{locale}");
                let keys = doc! { format!("{prefix}tenant"): 1, &slug: 1 };
                let filter = doc! { slug: { "$exists": true } };
                (keys, filter, prefix.is_empty().then_some(true))
            });
            assert_eq!(partial, expected);
        }
        let ctx = DbContext::default();
        for _ in 0..2 {
            create(&cms, &ctx, "posts", document! { "tenant": "a" }).await;
        }
        let post = document! { "tenant": "a", "slug": { "en": "one" } };
        create(&cms, &ctx, "posts", post.clone()).await;
        let again = cms.db.create(&ctx, Create::new("posts", post)).await;
        assert!(again.unwrap_err().is("ValidationError"));
    })
    .await;
}

#[tokio::test]
async fn places_are_only_searched_in_points() {
    with_database("points", async |db, database| {
        let posts = Collection::new("posts")
            .versions(false)
            .field(text("title"))
            .field(point("place"))
            .field(array("stops").field(point("place")));
        let cms = start(Config::new("secret", db).collection(posts)).await;
        let ctx = DbContext::default();
        let place = json!({ "type": "Point", "coordinates": [8.5, 47.4] });
        let stops = json!([{ "place": place }, {}, { "place": null }]);
        let post = document! { "title": "One", "place": place, "stops": stops };
        create(&cms, &ctx, "posts", post).await;
        let stored = stored(&database, "posts").await.remove(0);
        let stops = stored.get_array("stops").unwrap();
        assert!(stops[1..].iter().all(|stop| *stop == doc! {}.into()));
        let square = json!({
            "type": "Polygon",
            "coordinates": [[[8, 47], [9, 47], [9, 48], [8, 48], [8, 47]]],
        });
        let cases = [
            ("near", json!("8.5,47.4,1000"), 1),
            ("near", json!("8.5,47.4"), 0),
            ("near", json!("8.5,1000,1000"), 0),
            ("near", json!("x,47.4,1000"), 0),
            ("within", square.clone(), 1),
            ("intersects", square, 1),
            ("within", json!("x"), 0),
            ("intersects", json!({ "type": "Point" }), 0),
        ];
        for (operator, value, count) in cases {
            let search = |path: &str| {
                let filter = json!({ path: { operator: value } });
                cms.db.find(&ctx, Find::new("posts").filter(filter))
            };
            let found = search("place").await.unwrap();
            assert_eq!(found.docs.len(), count, "{operator} {value}");
            let error = search("title").await.unwrap_err();
            let path = format!("title.{operator}");
            assert_eq!(error.data, Some(json!([{ "path": path }])));
        }
    })
    .await;
}

#[tokio::test]
async fn a_path_that_goes_on_behind_an_id_is_refused() {
    with_database("behind", async |db, _| {
        let posts = Collection::new("posts").field(relationship("next", "posts"));
        let cms = start(Config::new("secret", db).collection(posts)).await;
        for path in ["id.more", "next.id.more"] {
            let find = Find::new("posts").filter(json!({ path: { "equals": 1 } }));
            let error = cms.db.find(&DbContext::default(), find).await.unwrap_err();
            assert!(error.is("QueryError"), "{path}: {error:?}");
        }
    })
    .await;
}

#[tokio::test]
async fn text_from_a_query_string_is_converted() {
    with_database("converted", async |db, _| {
        let posts = Collection::new("posts")
            .versions(false)
            .field(text("title"))
            .field(number("rank"))
            .field(checkbox("done"));
        let cms = start(Config::new("secret", db).collection(posts)).await;
        let ctx = DbContext::default();
        for post in [
            json!({ "title": "a", "rank": 0, "done": false }),
            json!({ "title": "b", "rank": 2, "done": true }),
            json!({ "title": "c" }),
        ] {
            create(&cms, &ctx, "posts", post.as_object().unwrap().clone()).await;
        }
        let cases = [
            ("done", "equals", json!("0"), "a"),
            ("done", "equals", json!("True"), "b"),
            ("rank", "exists", json!("2"), "ab"),
            ("rank", "exists", json!("false"), "c"),
            ("rank", "in", json!("0,2"), "ab"),
            ("rank", "not_in", json!(["", "2"]), "a"),
            ("title", "exists", json!("2"), ""),
        ];
        for (path, operator, value, expected) in cases {
            let find = Find::new("posts")
                .filter(json!({ path: { operator: value } }))
                .sort([".rank", "title", "-title.", "$x"]);
            let found = titles(&cms, &ctx, find).await;
            let found: String = found.iter().filter_map(Value::as_str).collect();
            assert_eq!(found, expected, "{path} {operator} {value}");
        }
    })
    .await;
}

#[tokio::test]
async fn documents_without_a_matching_joined_one_are_found() {
    with_database("without", async |db, _| {
        let topics = Collection::new("topics")
            .versions(false)
            .field(text("title"))
            .field(join("main", "articles", "topic"))
            .field(join("all", "articles", "more.topics"))
            .field(join("listed", "articles", "rows.topics"))
            .field(join("placed", "articles", "layout.rows.topics"));
        let many = || relationship("topics", "topics").has_many(true);
        let list = || Block::new("list").field(array("rows").field(many()));
        let articles = Collection::new("articles")
            .versions(false)
            .field(text("title"))
            .field(relationship("topic", "topics"))
            .field(group("more").field(many()))
            .field(array("rows").field(many()))
            .field(blocks("layout").block(list()));
        let config = Config::new("secret", db)
            .collection(topics)
            .collection(articles);
        let cms = start(config).await;
        let ctx = DbContext::default();
        let mut ids = Vec::new();
        for title in ["public", "hidden", "both", "none"] {
            let topic = create(&cms, &ctx, "topics", document! { "title": title }).await;
            ids.push(topic["id"].clone());
        }
        create(&cms, &ctx, "articles", document! { "title": "public" }).await;
        for (title, found) in [("public", [0, 2]), ("hidden", [1, 2])] {
            for id in found.map(|index| ids[index].clone()) {
                let article = document! {
                    "title": title,
                    "topic": id.clone(),
                    "more": { "topics": [id.clone()] },
                    "rows": [{}, { "topics": [id.clone()] }],
                    "layout": [{ "blockType": "list", "rows": [{ "topics": [id] }] }],
                };
                create(&cms, &ctx, "articles", article).await;
            }
        }
        for name in ["main", "all", "listed", "placed"] {
            for (operator, filter, expected) in [
                (
                    "contains",
                    json!({ "title": { "equals": "public" } }),
                    vec!["public", "both"],
                ),
                (
                    "not_equals",
                    json!({ "title": { "equals": "public" } }),
                    vec!["hidden", "none"],
                ),
                (
                    "not_equals",
                    json!({ "topic.title": { "equals": "both" } }),
                    vec!["public", "hidden", "none"],
                ),
                ("not_equals", json!({}), vec!["none"]),
            ] {
                let filter = Where::from(json!({ name: { operator: filter } }));
                let find = Find::new("topics").filter(filter).sort(Sort::from("id"));
                assert_eq!(titles(&cms, &ctx, find).await, expected, "{name}");
            }
        }
    })
    .await;
}

#[tokio::test]
async fn documents_without_a_value_are_found() {
    with_database("nothing", async |db, _| {
        let tags = Collection::new("tags").versions(false).field(text("title"));
        let posts = Collection::new("posts")
            .versions(false)
            .field(text("title"))
            .field(text("note"))
            .field(relationship("tag", "tags"))
            .field(relationship("tags", "tags").has_many(true))
            .field(relationship("any", ["posts", "tags"]));
        let config = Config::new("secret", db).collection(tags).collection(posts);
        let cms = start(config).await;
        let ctx = DbContext::default();
        let tag = create(&cms, &ctx, "tags", document! { "title": "x" }).await;
        let full = document! {
            "title": "full",
            "note": "x",
            "tag": tag["id"].clone(),
            "tags": [tag["id"].clone()],
            "any": { "relationTo": "tags", "value": tag["id"].clone() },
        };
        create(&cms, &ctx, "posts", full).await;
        create(&cms, &ctx, "posts", document! { "title": "empty" }).await;
        for (operator, value, expected) in [
            ("in", Value::Null, "empty"),
            ("all", Value::Null, "empty"),
            ("not_in", Value::Null, "full"),
        ] {
            for path in ["note", "tag", "any"] {
                let filter = json!({ path: { operator: value.clone() } });
                let find = Find::new("posts").filter(filter);
                assert_eq!(
                    titles(&cms, &ctx, find).await,
                    [expected],
                    "{path} {operator}"
                );
            }
        }
        for path in ["tag.id", "tags.id"] {
            for (value, expected) in [(true, "full"), (false, "empty")] {
                let find = Find::new("posts").filter(json!({ path: { "exists": value } }));
                assert_eq!(titles(&cms, &ctx, find).await, [expected], "{path} {value}");
            }
        }
    })
    .await;
}

#[tokio::test]
async fn join_fields_are_put_where_a_translated_group_has_its_values() {
    with_database("translated", async |db, _| {
        let categories = Collection::new("categories").versions(false).field(
            group("details")
                .localized()
                .field(text("label"))
                .field(join("posts", "posts", "category")),
        );
        let posts = Collection::new("posts")
            .versions(false)
            .field(relationship("category", "categories"));
        let config = Config::new("secret", db)
            .localization(Localization::new(["en", "es"].map(Into::into), "en"))
            .collection(categories)
            .collection(posts);
        let cms = start(config).await;
        let ctx = DbContext::default();
        let label = |label: &str| json!({ "label": label });
        for (details, locales) in [
            (json!({ "en": label("a") }), vec!["en"]),
            (json!({ "en": label("a"), "es": {} }), vec!["en"]),
            (json!({ "en": label("a"), "es": label("b") }), vec!["es"]),
            (json!({}), vec!["es"]),
        ] {
            let category = document! { "details": details };
            let id = create(&cms, &ctx, "categories", category).await["id"].clone();
            create(&cms, &ctx, "posts", document! { "category": id.clone() }).await;
            let find = Find {
                locale: Some("es".into()),
                filter: field("id").equals(id),
                ..Find::new("categories")
            };
            let found = cms.db.find(&ctx, find).await.unwrap().docs.remove(0);
            let details = found["details"].as_object().unwrap();
            let joined = details.iter().filter(|(_, details)| {
                let docs = details["posts"]["docs"].as_array();
                docs.is_some_and(|docs| docs.len() == 1)
            });
            assert_eq!(
                joined.map(|(locale, _)| locale).collect::<Vec<_>>(),
                locales
            );
        }
    })
    .await;
}

#[tokio::test]
async fn taken_values_are_named_by_their_field() {
    with_database("taken", async |db, _| {
        let posts = Collection::new("posts")
            .versions(false)
            .field(text("id"))
            .field(text("short_name").unique())
            .field(group("meta").field(text("tag_name").unique()));
        let cms = start(Config::new("secret", db).collection(posts)).await;
        let ctx = DbContext::default();
        let post = document! { "id": "a", "short_name": "a", "meta": { "tag_name": "a" } };
        create(&cms, &ctx, "posts", post).await;
        create(&cms, &ctx, "posts", document! { "id": "b" }).await;
        for (data, path) in [
            (document! { "id": "a" }, "_id"),
            (document! { "id": "c", "short_name": "a" }, "short_name"),
            (
                document! { "id": "c", "meta": { "tag_name": "a" } },
                "meta.tag_name",
            ),
        ] {
            let error = cms
                .db
                .create(&ctx, Create::new("posts", data.clone()))
                .await;
            let error = error.unwrap_err();
            assert_eq!(error.data.as_ref().unwrap()["errors"][0]["path"], path);
            if path == "_id" {
                continue;
            }
            let update = UpdateOne::new("posts", data).filter(field("id").equals("b"));
            let error = cms.db.update_one(&ctx, update).await.unwrap_err();
            assert_eq!(error.data.as_ref().unwrap()["errors"][0]["path"], path);
        }
    })
    .await;
}

#[tokio::test]
async fn translated_values_lose_empty_objects_like_in_mongoose() {
    with_database("empty", async |db, database| {
        let pages = Collection::new("pages")
            .versions(false)
            .field(
                group("details")
                    .localized()
                    .field(text("label"))
                    .field(group("nested").field(text("label"))),
            )
            .field(json("data").localized())
            .field(text("tags").has_many(true).localized())
            .field(point("place"))
            .field(
                group("group")
                    .field(text("label").localized())
                    .field(point("place")),
            );
        let config = Config::new("secret", db)
            .localization(Localization::new(["en", "es"].map(Into::into), "en"))
            .collection(pages);
        let cms = start(config).await;
        let ctx = DbContext::default();
        let data = document! {
            "details": { "en": {}, "es": { "nested": {} } },
            "data": { "en": { "a": {}, "b": [{}, { "c": {} }], "d": { "e": {}, "f": 1 } }, "es": {} },
        };
        let id = create(&cms, &ctx, "pages", data).await["id"].clone();
        let page = stored(&database, "pages").await.remove(0);
        assert_eq!(page["details"], doc! { "es": { "nested": {} } }.into());
        let data = doc! { "en": { "b": [{}, {}], "d": { "f": 1 } } };
        assert_eq!(page["data"], data.into());

        let update = |data| UpdateOne::new("pages", data).filter(field("id").equals(id.clone()));
        let list = document! { "tags": ["a"] };
        cms.db.update_one(&ctx, update(list.clone())).await.unwrap();
        let page = stored(&database, "pages").await.remove(0);
        assert_eq!(page["tags"], doc! {}.into());
        let nested = document! { "group": { "label": ["a"] } };
        cms.db.update_one(&ctx, update(nested)).await.unwrap_err();
        let place = document! { "place": true };
        let nested = document! { "group": place.clone() };
        cms.db.update_one(&ctx, update(nested)).await.unwrap();
        let page = stored(&database, "pages").await.remove(0);
        assert_eq!(page["group"], doc! {}.into());
        cms.db.update_one(&ctx, update(place)).await.unwrap_err();
        let create = Create::new("pages", list);
        cms.db.create(&ctx, create).await.unwrap_err();
    })
    .await;
}

#[tokio::test]
async fn a_transaction_that_was_rolled_back_early_is_an_error() {
    with_database("rolled_back_early", async |db, database| {
        let cms = start(config(db)).await;
        let lost = Error::lost_transaction().message.clone();
        let req: Req = cms.request(RequestOptions::default());
        let work = req.transaction(|req| async move {
            let id = req.transaction.clone().unwrap();
            let ctx = DbContext {
                transaction: Some(id.clone()),
                ..DbContext::default()
            };
            create(&req.cms, &ctx, "posts", document! { "title": "first" }).await;
            req.cms.rollback_transaction(&id).await?;
            let second = Create::new("posts", document! { "title": "second" });
            Ok(req.cms.db.create(&ctx, second).await.unwrap_err())
        });
        assert_eq!(work.await.unwrap_err().message, lost);
        assert!(stored(&database, "posts").await.is_empty());

        let id = cms.db.begin_transaction().await.unwrap().unwrap();
        cms.db.rollback_transaction(&id).await.unwrap();
        cms.db.rollback_transaction(&id).await.unwrap();
        let error = cms.db.commit_transaction(&id).await.unwrap_err();
        assert_eq!(error.message, lost);
    })
    .await;
}
