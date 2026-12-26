use std::{
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use cargohold_contracts::{
    Block, Clause, Cms, CmsParts, Collection, Config, DatabaseAdapter, Error, Joins, KvAdapter,
    Localization, Memory, Operations, Req, RequestOptions, Result, SanitizedCollection,
    SanitizedConfig, SanitizedJoin, Sort, Value, Where, blocks, date, field, group, join, json,
    relationship, text,
};
use cargohold_query::{
    Queried, QueryCheck, Scope, append_version, collection_version_fields, joins_for,
    resolve_virtual_fields,
};
use serde_json::json as value;

fn run<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("not ready"),
    }
}

fn posts() -> Collection {
    Collection::new("posts")
        .drafts(true)
        .read_access(|_| true)
        .field(date("updatedAt"))
        .field(text("title"))
        .field(text("headline").localized())
        .field(text("token").hidden())
        .field(text("note").read_access(|_| false))
        .field(group("meta").field(text("token").hidden()))
        .field(relationship("author", "people"))
        .field(relationship("editors", "people").has_many(true))
        .field(relationship("owner", "vault"))
        .field(relationship("source", ["people", "vault"]))
        .field(json("data"))
        .field(text("authorName").virtual_path("author.name"))
        .field(text("computed").virtual_field())
        .field(join("comments", "comments", "post"))
        .field(join("mentions", ["comments", "vault"], "post"))
        .field(
            blocks("content")
                .block(
                    Block::new("quote")
                        .field(text("quote"))
                        .field(text("internal").hidden())
                        .field(text("reviewed").read_access(|_| false)),
                )
                .block(Block::new("nested").field(blocks("content").block("nested"))),
        )
}

fn cms() -> Cms {
    let config = Config::new("secret", Memory)
        .localization(Localization::new(["en".into(), "de".into()], "en"))
        .block(Block::new("nested").field(blocks("content").block("nested")))
        .collection(posts())
        .collection(
            Collection::new("people")
                .read_access(|_| field("role").equals("public"))
                .field(text("name"))
                .field(text("role"))
                .field(text("secret").hidden())
                .field(text("salary").read_access(|_| false))
                .field(relationship("friends", "people").has_many(true)),
        )
        .collection(
            Collection::new("comments")
                .read_access(|_| field("visible").equals(true))
                .field(text("body"))
                .field(text("visible"))
                .field(relationship("post", "posts")),
        )
        .collection(
            Collection::new("vault")
                .read_access(|_| false)
                .field(text("code")),
        );
    run(async {
        let mut collections: Vec<SanitizedCollection> = config
            .collections
            .into_iter()
            .map(SanitizedCollection::from)
            .collect();
        let posts = &mut collections[0];
        let join = SanitizedJoin {
            field: join("comments", "comments", "post").into(),
            join_path: "comments".into(),
            localized_path: Some("post".into()),
            parent_is_localized: false,
            target_field: Some(relationship("post", "posts").into()),
        };
        posts.joins.insert("comments".into(), vec![join]);
        let config = Arc::new(SanitizedConfig {
            collections: collections.into_iter().map(Arc::new).collect(),
            globals: Vec::new(),
            blocks: config
                .blocks
                .into_iter()
                .map(|block| Arc::new(block.into()))
                .collect(),
            settings: config.settings,
        });
        let db = DatabaseAdapter::connect(&Memory, config.clone()).await?;
        let kv = KvAdapter::connect(&Memory, db.clone()).await?;
        Ok::<_, Error>(Cms::new(CmsParts {
            config,
            db,
            email: None,
            kv,
            operations: Operations::default(),
        }))
    })
    .unwrap()
}

fn message<T>(result: Result<T>) -> String {
    match result {
        Ok(_) => "fine".into(),
        Err(error) => error.message.replace("cannot be queried", "x"),
    }
}

fn check(req: &Req, filter: impl Into<Where>, override_access: bool) -> Result<Value> {
    let collection = req.cms.collection("posts")?;
    run(QueryCheck::new(req, override_access).filter(collection, filter.into()))
        .map(|filter| value!(filter))
}

fn equals(path: &str) -> Where {
    field(path).equals("a")
}

#[test]
fn wrong_paths_are_named_before_a_join_that_cannot_be_queried() {
    let cms = cms();
    let req = cms.request(RequestOptions::default());
    let mentions = equals("mentions.body");
    assert_eq!(
        message(check(&req, mentions.clone(), false)),
        "Not supported"
    );
    for filter in [
        mentions.clone().and(equals("missing")),
        equals("missing").and(mentions),
    ] {
        assert_eq!(
            message(check(&req, filter, false)),
            "The following path x: missing"
        );
    }
}

#[test]
fn hidden_and_protected_fields_cannot_be_queried() {
    let cms = cms();
    let req = cms.request(RequestOptions::default());
    for (path, allowed, overridden) in [
        ("title", true, true),
        ("id", true, true),
        ("token", false, true),
        ("note", false, true),
        ("meta.token", false, true),
        ("missing", false, false),
        ("title.more", false, false),
        ("computed", false, false),
        ("content.quote", true, true),
        ("content.internal", false, true),
        ("content.reviewed", false, true),
        ("content.blockType", true, true),
        ("content.blockType.more", false, false),
        ("content.content.blockType", true, true),
        ("author.name", true, true),
        ("author.secret", false, false),
        ("author.salary", false, true),
        ("author.friends.salary", false, true),
        ("owner", true, true),
        ("owner.code", false, true),
        ("source.value", true, true),
        ("source.relationTo", true, true),
        ("source.name", false, false),
        ("comments.body", true, true),
        ("data.some.key", true, true),
        ("data.some.ke'y", false, false),
        ("headline", true, true),
        ("headline.de", true, true),
        ("headline.fr", false, false),
    ] {
        for (override_access, is_fine) in [(false, allowed), (true, overridden)] {
            let message = message(check(&req, equals(path), override_access));
            assert_eq!(
                message == "fine",
                is_fine,
                "{path} {override_access}: {message}"
            );
            assert!(
                is_fine || message.starts_with("The following path"),
                "{path}: {message}"
            );
        }
    }
    let filter = equals("title").or(field("token").like("a").and(equals("meta__token")));
    assert_eq!(
        message(check(&req, filter, false)),
        "The following paths x: token, meta.token"
    );
}

#[test]
fn queries_across_relationships_keep_to_readable_documents() {
    let cms = cms();
    let req = cms.request(RequestOptions::default());
    let filter = |filter: Where| check(&req, filter, false).unwrap();
    assert_eq!(
        filter(equals("author.name")),
        value!({
            "author.name": { "equals": "a" },
            "and": [{ "author.role": { "equals": "public" } }],
        })
    );
    let person = value!({ "and": [
        { "name": { "equals": "a" } },
        { "role": { "equals": "public" } },
    ] });
    assert_eq!(
        filter(equals("editors.name")),
        value!({ "and": [{ "editors": { "contains": person } }] })
    );
    assert_eq!(
        filter(field("editors").contains(equals("name"))),
        value!({ "editors": { "contains": person } })
    );
    assert_eq!(
        filter(equals("author.friends.name")),
        value!({ "and": [{ "and": [
            { "author.friends": { "contains": person } },
            { "author.role": { "equals": "public" } },
        ] }] })
    );
    assert_eq!(
        filter(equals("comments.body")),
        value!({ "and": [{ "comments": { "contains": { "and": [
            { "body": { "equals": "a" } },
            { "visible": { "equals": true } },
        ] } } }] })
    );
    assert_eq!(
        filter(field("comments").equals(1)),
        value!({ "and": [{ "comments": { "contains": { "and": [
            { "id": { "equals": 1 } },
            { "visible": { "equals": true } },
        ] } } }] })
    );
    assert_eq!(
        filter(field("comments").exists(false)),
        value!({ "and": [{ "or": [
            { "comments": { "contains": { "and": [
                { "id": { "exists": false } },
                { "visible": { "equals": true } },
            ] } } },
            { "comments": { "not_equals": { "visible": { "equals": true } } } },
        ] }] })
    );
    assert_eq!(
        value!(check(&req, field("comments").equals(1), true).unwrap()),
        value!({ "comments.id": { "equals": 1 } })
    );
    for path in ["author", "author.id", "editors.id"] {
        let own = field(path).equals(1);
        assert_eq!(filter(own.clone()), value!(own), "{path}");
    }
    let own = equals("author.name");
    assert_eq!(check(&req, own.clone(), true).unwrap(), value!(own));
}

#[test]
fn nested_queries_are_checked() {
    let cms = cms();
    let req = cms.request(RequestOptions::default());
    for (filter, expected) in [
        (field("editors").contains(equals("name")), "fine"),
        (field("editors").equals(equals("name")), "fine"),
        (
            field("editors").contains(equals("salary")),
            "The following path x: salary",
        ),
        (
            field("editors").contains(field("friends").contains(equals("secret"))),
            "The following path x: secret",
        ),
        (
            field("editors").like(equals("name")),
            "The following path x: editors",
        ),
        (
            field("title").contains(equals("name")),
            "The following path x: title",
        ),
    ] {
        assert_eq!(message(check(&req, filter, false)), expected);
    }
}

#[test]
fn sorting_needs_read_access() {
    let cms = cms();
    let req = cms.request(RequestOptions::default());
    let collection = cms.collection("posts").unwrap();
    let sort = |key: &str| {
        let sort = Sort(vec![key.into()]);
        message(run(
            QueryCheck::new(&req, false).sort(collection, Some(&sort))
        ))
    };
    for key in ["-title", "id", "author.name", "missing"] {
        assert_eq!(sort(key), "fine", "{key}");
    }
    for key in ["-token", "note", "meta.token", "author.salary"] {
        assert_ne!(sort(key), "fine", "{key}");
    }
}

#[test]
fn long_paths_and_recursive_blocks_are_cheap() {
    let cms = cms();
    let req = cms.request(RequestOptions::default());
    let deep = |length: usize| format!("{}title", "content.".repeat(length));
    assert_ne!(message(check(&req, equals(&deep(60)), false)), "fine");
    assert_ne!(message(check(&req, equals(&deep(100_000)), false)), "fine");
}

#[test]
fn versions_are_checked_with_their_own_fields() {
    let cms = cms();
    let req = cms.request(RequestOptions::default());
    let collection = cms.collection("posts").unwrap();
    let fields = collection_version_fields(&cms.config, collection);
    let check = |filter: Where| {
        let scope = Scope::versions(Queried::Collection(collection), &fields);
        message(run(QueryCheck::new(&req, false).filter(scope, filter)))
    };
    for filter in [
        equals("version.title"),
        equals("parent"),
        equals("latest"),
        equals("updatedAt"),
        append_version(equals("id").or(equals("title"))),
    ] {
        assert_eq!(check(filter), "fine");
    }
    for path in ["title", "version.token", "version.note", "version.missing"] {
        assert_ne!(check(equals(path)), "fine", "{path}");
    }
}

#[test]
fn virtual_fields_are_replaced_by_their_path() {
    let cms = cms();
    let posts = cms.collection("posts").unwrap();
    let filter = equals("authorName").and(equals("title").or(equals("authorName")));
    assert_eq!(
        value!(resolve_virtual_fields(
            &cms.config,
            &posts.flattened_fields,
            filter
        )),
        value!(equals("author.name").and(equals("title").or(equals("author.name"))))
    );
    for (filter, path) in [
        (value!({ "authorName": { "nope": 1 } }), "author.name.nope"),
        (value!({ "authorName": [] }), "author.name"),
    ] {
        let filter = resolve_virtual_fields(&cms.config, &posts.flattened_fields, filter.into());
        assert_eq!(filter.0[0], Clause::Invalid(path.into()));
    }
}

#[test]
fn joins_carry_the_access_rule_of_their_collection() {
    let cms = cms();
    let req = cms.request(RequestOptions::default());
    let posts = cms.collection("posts").unwrap();
    let joins = |joins: Value, override_access: bool| {
        let joins: Joins = serde_json::from_value(joins).unwrap();
        run(joins_for(&req, posts, Some(joins), override_access)).map(|joins| value!(joins))
    };
    assert_eq!(
        joins(value!({}), false).unwrap(),
        value!({ "comments": { "where": { "visible": { "equals": true } } } })
    );
    assert_eq!(
        joins(value!({ "comments": false }), false).unwrap(),
        value!({ "comments": false })
    );
    let query = value!({ "comments": { "limit": 1, "where": { "body": { "equals": "a" } } } });
    assert_eq!(joins(query.clone(), true).unwrap(), query);
    assert_eq!(
        joins(query, false).unwrap(),
        value!({ "comments": { "limit": 1, "where": { "and": [
            { "body": { "equals": "a" } },
            { "visible": { "equals": true } },
        ] } } })
    );
    let unknown = value!({ "comments": { "where": { "missing": { "equals": "a" } } } });
    assert!(joins(unknown, true).is_err());
}
