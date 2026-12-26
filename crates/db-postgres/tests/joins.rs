mod common;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use cargohold::{
    Access, AccessArgs, Block, Cms, Collection, Config, Create, Document, FindById, Id, LocalApi,
    Localization, UpdateById, Value, Where, array, blocks,
    db::{DbContext, Find},
    document, field, group, join, json, relationship, text,
};
use common::{start_app, with_database};

#[derive(Clone, Default)]
struct Rules(Arc<Mutex<HashMap<String, Access>>>);

impl Rules {
    fn set(&self, slug: &str, access: impl Into<Access>) {
        self.0.lock().unwrap().insert(slug.into(), access.into());
    }

    fn apply(&self, collection: Collection) -> Collection {
        let rules = self.clone();
        collection.read_access(move |args: AccessArgs| {
            let rule = rules.0.lock().unwrap().get(&args.slug).cloned();
            rule.unwrap_or(Access::Allow)
        })
    }
}

async fn create(cms: &Cms, slug: &str, data: Document) -> Value {
    let args = Create::new(slug, data).override_access(true);
    cms.create(args).await.unwrap()["id"].clone()
}

async fn read(cms: &Cms, slug: &str, id: &Value, joins: Value) -> Document {
    let id: Id = serde_json::from_value(id.clone()).unwrap();
    let joins = serde_json::from_value::<cargohold::Joins>(joins).unwrap();
    let args = FindById::new(slug, id).depth(0).joins(joins);
    cms.find_by_id(args).await.unwrap().unwrap()
}

fn target(slug: &str, id: &Value) -> Value {
    json!({ "relationTo": slug, "value": id })
}

async fn polymorphic(db: cargohold_db_postgres::Postgres, rules: &Rules) -> Cms {
    let child = |slug: &str| {
        let child = Collection::new(slug)
            .versions(false)
            .field(text("title"))
            .field(relationship("parent", "parents"));
        rules.apply(child)
    };
    let parents = Collection::new("parents").versions(false).field(join(
        "children",
        ["articles", "notes"],
        "parent",
    ));
    let config = Config::new("secret", db)
        .collection(rules.apply(parents))
        .collection(child("articles"))
        .collection(child("notes"));
    start_app(config).await.unwrap()
}

#[test]
fn leaves_out_collections_nobody_may_read() {
    with_database("join_denied", async |db| {
        let rules = Rules::default();
        let cms = polymorphic(db, &rules).await;
        let parent = create(&cms, "parents", document! {}).await;
        let child = document! { "title": "child", "parent": parent.clone() };
        let article = create(&cms, "articles", child.clone()).await;
        let note = create(&cms, "notes", child).await;
        for (denied, slug, id) in [
            ("articles", "notes", &note),
            ("notes", "articles", &article),
        ] {
            rules.set(denied, false);
            rules.set(slug, true);
            let joins = json!({ "children": { "count": true, "limit": 1 } });
            let children = &read(&cms, "parents", &parent, joins).await["children"];
            assert_eq!(children["docs"], json!([target(slug, id)]));
            assert_eq!(children["totalDocs"], 1);
        }
    });
}

#[test]
fn hides_that_there_is_more_than_one_may_read() {
    with_database("join_pages", async |db| {
        let rules = Rules::default();
        let cms = polymorphic(db, &rules).await;
        let parent = create(&cms, "parents", document! {}).await;
        let child = |title: &str| document! { "title": title, "parent": parent.clone() };
        let readable = create(&cms, "notes", child("Readable")).await;
        rules.set("articles", false);
        rules.set("notes", field("title").equals("Readable"));
        let pages = async || {
            let mut pages = Vec::new();
            for count in [true, false] {
                for page in [1, 2, 3] {
                    let joins = json!({ "children": {
                        "count": count, "limit": 1, "page": page, "sort": "title"
                    } });
                    pages.push(read(&cms, "parents", &parent, joins).await["children"].clone());
                }
            }
            pages
        };
        let before = pages().await;
        assert_eq!(before[0]["docs"], json!([target("notes", &readable)]));
        assert_eq!(before[0]["totalDocs"], 1);
        assert_eq!(before[0]["hasNextPage"], false);
        for slug in ["articles", "notes"] {
            for title in ["Before readable", "Unrelated", "Z after readable"] {
                create(&cms, slug, child(title)).await;
            }
        }
        assert_eq!(pages().await, before);
    });
}

#[test]
fn keeps_to_the_parent_and_the_rule_of_each_collection() {
    with_database("join_rules", async |db| {
        let rules = Rules::default();
        let cms = polymorphic(db, &rules).await;
        let parent = create(&cms, "parents", document! {}).await;
        let other = create(&cms, "parents", document! {}).await;
        let child = |title: &str, parent: &Value| {
            document! { "title": title, "parent": parent.clone() }
        };
        let article = create(&cms, "articles", child("articles", &parent)).await;
        create(&cms, "articles", child("notes", &other)).await;
        rules.set("articles", field("parent").equals(parent.clone()));
        rules.set("notes", false);
        for (id, docs) in [
            (&parent, vec![target("articles", &article)]),
            (&other, vec![]),
        ] {
            let joins = json!({ "children": { "count": true } });
            let children = &read(&cms, "parents", id, joins).await["children"];
            assert_eq!(children["totalDocs"], docs.len());
            assert_eq!(children["docs"], Value::from(docs));
        }

        create(&cms, "articles", child("notes", &parent)).await;
        let note = create(&cms, "notes", child("notes", &parent)).await;
        create(&cms, "notes", child("articles", &parent)).await;
        rules.set("articles", field("id").is_in([article.clone()]));
        rules.set("notes", field("title").equals("notes"));
        for (page, expected) in [
            (1, target("articles", &article)),
            (2, target("notes", &note)),
        ] {
            let joins = json!({ "children": {
                "count": true, "limit": 1, "page": page, "sort": "title"
            } });
            let children = &read(&cms, "parents", &parent, joins).await["children"];
            assert_eq!(children["docs"], json!([expected]));
            assert_eq!(children["totalDocs"], 2);
        }
    });
}

#[test]
fn checks_the_rule_of_a_related_collection_on_every_read() {
    with_database("join_filter", async |db| {
        let rules = Rules::default();
        let filter: Where =
            serde_json::from_value(json!({ "and": [{ "author.name": { "exists": true } }] }))
                .unwrap();
        let categories = Collection::new("categories")
            .versions(false)
            .field(join("posts", "posts", "category").filter(filter));
        let posts = Collection::new("posts")
            .versions(false)
            .field(relationship("author", "authors"))
            .field(relationship("category", "categories"));
        let authors = Collection::new("authors")
            .versions(false)
            .field(text("name"));
        let config = Config::new("secret", db)
            .collection(rules.apply(categories))
            .collection(rules.apply(posts))
            .collection(rules.apply(authors));
        let cms = start_app(config).await.unwrap();
        let category = create(&cms, "categories", document! {}).await;
        let mut written = Vec::new();
        for name in ["first", "second"] {
            let author = create(&cms, "authors", document! { "name": name }).await;
            let post = document! { "author": author.clone(), "category": category.clone() };
            written.push((author, create(&cms, "posts", post).await));
        }
        for (author, post) in written {
            rules.set("authors", field("id").equals(author));
            let unknown = json!({ "posts.author": { "limit": 0 } });
            let found = read(&cms, "categories", &category, unknown).await;
            assert_eq!(found["posts"]["docs"], json!([post]));
        }
    });
}

#[test]
fn reads_joins_in_every_language() {
    with_database("joins_in_languages", async |db| {
        let details = group("details")
            .localized()
            .field(text("label"))
            .field(join("posts", "posts", "tag"));
        let tags = Collection::new("tags").versions(false).field(details);
        let posts = Collection::new("posts")
            .versions(false)
            .field(relationship("tag", "tags"));
        let config = Config::new("secret", db)
            .localization(Localization::new(["en", "de"].map(Into::into), "en"))
            .collection(tags)
            .collection(posts);
        let cms = start_app(config).await.unwrap();
        let both = create(&cms, "tags", document! { "details": { "label": "sea" } }).await;
        let english = create(&cms, "tags", document! { "details": { "label": "sky" } }).await;
        let id: Id = serde_json::from_value(both.clone()).unwrap();
        let data = document! { "details": { "label": "Meer" } };
        let args = UpdateById::new("tags", id, data).locale("de");
        cms.update_by_id(args.override_access(true)).await.unwrap();
        for tag in [&both, &english] {
            create(&cms, "posts", document! { "tag": tag }).await;
        }
        for (tag, locale, label) in [
            (&both, "en", "sea"),
            (&both, "de", "Meer"),
            (&english, "en", "sky"),
            (&english, "de", "sky"),
        ] {
            let id: Id = serde_json::from_value(tag.clone()).unwrap();
            let args = FindById::new("tags", id).depth(0).locale(locale);
            let found = cms.find_by_id(args.override_access(true)).await;
            let details = &found.unwrap().unwrap()["details"];
            assert_eq!(details["label"], label, "{locale}");
            let posts = details["posts"]["docs"].as_array().unwrap();
            assert_eq!(posts.len(), 1, "{label} {locale}");
        }
    });
}

#[test]
fn finds_documents_without_a_matching_joined_one() {
    with_database("join_without", async |db| {
        let topics = Collection::new("topics")
            .versions(false)
            .field(text("title"))
            .field(join("main", "articles", "topic"))
            .field(join("all", "articles", "more.topics"))
            .field(join("listed", "articles", "rows.topics"))
            .field(join("placed", "articles", "layout.rows.topics"));
        let rows = || array("rows").field(relationship("topics", "topics").has_many(true));
        let articles = Collection::new("articles")
            .versions(false)
            .field(text("title"))
            .field(relationship("topic", "topics"))
            .field(group("more").field(relationship("topics", "topics").has_many(true)))
            .field(rows())
            .field(blocks("layout").block(Block::new("list").field(rows())));
        let config = Config::new("secret", db)
            .collection(topics)
            .collection(articles);
        let cms = start_app(config).await.unwrap();
        let mut topics = Vec::new();
        for title in ["public", "hidden", "both", "none"] {
            topics.push(create(&cms, "topics", document! { "title": title }).await);
        }
        for (title, found) in [("public", [0, 2]), ("hidden", [1, 2])] {
            for index in found {
                let topic = &topics[index];
                let article = document! {
                    "title": title,
                    "topic": topic.clone(),
                    "more": { "topics": [topic.clone()] },
                    "rows": [{}, { "topics": [topic.clone()] }],
                    "layout": [{ "blockType": "list", "rows": [{ "topics": [topic.clone()] }] }],
                };
                create(&cms, "articles", article).await;
            }
        }
        for name in ["main", "all", "listed", "placed"] {
            for (filter, expected) in [
                (
                    json!({ "contains": { "title": { "equals": "public" } } }),
                    "public both",
                ),
                (
                    json!({ "not_equals": { "title": { "equals": "public" } } }),
                    "hidden none",
                ),
                (
                    json!({ "not_equals": { "topic.title": { "equals": "both" } } }),
                    "public hidden none",
                ),
                (json!({ "not_equals": {} }), "none"),
            ] {
                let filter = Where::from(json!({ name: filter }));
                let find = Find::new("topics").filter(filter).sort("id");
                let found = cms.db.find(&DbContext::default(), find).await.unwrap();
                let titles = found.docs.iter().map(|doc| doc["title"].as_str().unwrap());
                assert_eq!(titles.collect::<Vec<_>>().join(" "), expected, "{name}");
            }
        }
    });
}
