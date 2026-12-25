use cargohold::{
    Block, Cms, Collection, Config, Joins, Localization, Memory, RequestOptions, Result, Sort,
    Value, Where, array, blocks, checkbox, field, group, join, json as json_field, number,
    relationship, start, text,
};
use cargohold_query::{
    Queried, QueryCheck, Scope, collection_version_fields, joins_for, resolve_virtual_fields,
    resolve_virtual_sort,
};
use serde::Deserialize;
use serde_json::json;

fn collections() -> [Collection; 4] {
    [
        Collection::new("posts")
            .drafts(true)
            .read_access(|_| true)
            .field(text("title"))
            .field(text("headline").localized())
            .field(text("token").hidden())
            .field(text("note").read_access(|_| false))
            .field(
                group("meta")
                    .field(text("token").hidden())
                    .field(relationship("who", "people")),
            )
            .field(relationship("author", "people"))
            .field(relationship("editors", "people").has_many(true))
            .field(relationship("reviewer", "people").localized())
            .field(relationship("owner", "vault"))
            .field(relationship("source", ["people", "vault"]))
            .field(json_field("data"))
            .field(
                array("rows")
                    .field(text("id"))
                    .field(text("label"))
                    .field(text("private").read_access(|_| false)),
            )
            .field(text("authorName").virtual_path("author.name"))
            .field(text("computed").virtual_field())
            .field(join("comments", "comments", "post"))
            .field(
                blocks("content")
                    .block(
                        Block::new("quote")
                            .field(text("id"))
                            .field(text("quote"))
                            .field(text("internal").hidden())
                            .field(text("reviewed").read_access(|_| false)),
                    )
                    .block(
                        Block::new("plain")
                            .field(text("words"))
                            .field(number("reviewed")),
                    ),
            ),
        Collection::new("people")
            .read_access(|_| field("role").equals("public"))
            .field(text("name"))
            .field(text("role"))
            .field(text("secret").hidden())
            .field(text("salary").read_access(|_| false))
            .field(relationship("friends", "people").has_many(true))
            .field(relationship("boss", "people")),
        Collection::new("comments")
            .read_access(|_| field("visible").equals(true))
            .field(text("body"))
            .field(checkbox("visible"))
            .field(relationship("post", "posts")),
        Collection::new("vault")
            .read_access(|_| false)
            .field(text("code")),
    ]
}

const DIFFERENT: [&str; 4] = [
    "comments.post.title",
    "editors.boss.boss.role",
    "editors.boss.name",
    "editors.friends.name",
];

#[derive(Debug, Deserialize)]
struct Case {
    #[serde(rename = "where")]
    filter: Option<Value>,
    versions: Option<Value>,
    sort: Option<Sort>,
    joins: Option<Joins>,
    locale: String,
    answer: Value,
    overridden: Value,
}

async fn answer(cms: &Cms, case: &Case, override_access: bool) -> Result<Value> {
    let req = cms.request(RequestOptions {
        locale: Some(case.locale.as_str().into()),
        ..RequestOptions::default()
    });
    let collection = cms.collection("posts")?;
    let fields = &collection.flattened_fields;
    let mut check = QueryCheck::new(&req, override_access);
    if let Some(filter) = &case.filter {
        let filter = Where::from(filter.clone());
        let filter = resolve_virtual_fields(&cms.config, fields, filter);
        return check
            .filter(collection, filter)
            .await
            .map(|filter| json!(filter));
    }
    if let Some(filter) = &case.versions {
        let fields = collection_version_fields(&cms.config, collection);
        let scope = Scope::versions(Queried::Collection(collection), &fields);
        let filter = Where::from(filter.clone());
        let filter = QueryCheck::new(&req, override_access)
            .filter(scope, filter)
            .await?;
        return Ok(json!(filter));
    }
    if let Some(sort) = &case.sort {
        let sort = resolve_virtual_sort(fields, sort);
        check.sort(collection, Some(&sort)).await?;
        return Ok(json!(sort));
    }
    let joins = joins_for(&req, collection, case.joins.clone(), override_access).await?;
    Ok(json!(joins))
}

fn conditions(filter: &Value, found: &mut Vec<String>) {
    let Some(filter) = filter.as_object() else {
        found.push(filter.to_string());
        return;
    };
    for (key, value) in filter {
        match (key.as_str(), value) {
            ("and", Value::Array(filters)) => {
                filters.iter().for_each(|filter| conditions(filter, found));
            }
            ("or", Value::Array(filters)) => {
                found.push(format!(
                    "or {:?}",
                    filters.iter().map(simple).collect::<Vec<_>>()
                ));
            }
            (path, Value::Object(operators)) => {
                for (operator, value) in operators {
                    let value = if let ("sort", Some(key)) = (operator.as_str(), value.get(0)) {
                        key.to_string()
                    } else if value.is_object() {
                        format!("{:?}", simple(value))
                    } else {
                        value.to_string()
                    };
                    found.push(format!("{path} {operator} {value}"));
                }
            }
            (path, value) => found.push(format!("{path} {value}")),
        }
    }
}

fn simple(answer: &Value) -> Vec<String> {
    let mut found = Vec::new();
    if let Some(message) = answer.as_str() {
        let paths = message.split_once(": ").map_or(message, |(_, paths)| paths);
        found.extend(paths.split(", ").map(Into::into));
    } else {
        conditions(answer, &mut found);
    }
    found.sort();
    found.dedup();
    found
}

#[test]
fn queries_are_checked_like_in_payload() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let config = Config::new("secret", Memory)
            .localization(Localization::new(["en".into(), "de".into()], "en"));
        let config = collections().into_iter().fold(config, Config::collection);
        let cms = start(config).await.unwrap();
        let mut different = Vec::new();
        for line in include_str!("payload/answers.jsonl").lines() {
            let case: Case = serde_json::from_str(line).unwrap();
            let is_join = case.filter.is_none() && case.versions.is_none() && case.sort.is_none();
            if is_join && cms.collection("posts").unwrap().joins.is_empty() {
                continue;
            }
            let path = case.filter.as_ref().and_then(|filter| {
                let (path, _) = filter.as_object()?.iter().next()?;
                Some(path.as_str())
            });
            let is_different = path.is_some_and(|path| DIFFERENT.contains(&path));
            for (override_access, expected) in [(false, &case.answer), (true, &case.overridden)] {
                let answer = match answer(&cms, &case, override_access).await {
                    Ok(answer) => answer,
                    Err(error) => error.message.clone().into(),
                };
                let is_same = simple(&answer) == simple(expected);
                if is_same == (is_different && !override_access) {
                    different.push(format!(
                        "{override_access} {line}\n    payload {:?}\n    here    {:?}",
                        simple(expected),
                        simple(&answer)
                    ));
                }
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
