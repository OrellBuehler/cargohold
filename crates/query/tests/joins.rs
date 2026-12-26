use cargohold::{
    Access, AccessArgs, Cms, Collection, Config, Create, DeleteById, Document, Find, LocalApi,
    Start, Value, Where, db::PushSchema, document, field, join, json, relationship, sqlite,
    start_with, text,
};

async fn create(cms: &Cms, slug: &str, data: Document) -> Value {
    let args = Create::new(slug, data).override_access(true);
    cms.create(args).await.unwrap()["id"].clone()
}

async fn found(cms: &Cms, slug: &str, filter: &Value, sees_all: bool) -> String {
    let args = Find::new(slug)
        .filter(Where::from(filter.clone()))
        .sort("title")
        .depth(0)
        .override_access(sees_all);
    let Ok(found) = cms.find(args).await else {
        return "refused".into();
    };
    let titles = found.docs.iter().map(|doc| doc["title"].as_str().unwrap());
    titles.collect::<Vec<_>>().join(" ")
}

async fn hides_documents_as_if_they_were_gone(name: &str, has_text_ids: bool) {
    let directory = format!("cargohold-query-{name}-{}", std::process::id());
    let directory = std::env::temp_dir().join(directory);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let db = sqlite(format!("file:{}/test.db", directory.display()));

    let mut articles = Collection::new("articles")
        .versions(false)
        .read_access(|_: AccessArgs| Access::Where(field("title").equals("shown")))
        .field(text("title"))
        .field(relationship("topics", "topics").has_many(true));
    if has_text_ids {
        articles = articles.field(text("id"));
    }
    let topics = Collection::new("topics")
        .versions(false)
        .read_access(|_: AccessArgs| Access::Allow)
        .field(text("title"))
        .field(join("articles", "articles", "topics"));
    let rooms = Collection::new("rooms")
        .versions(false)
        .read_access(|_: AccessArgs| Access::Allow)
        .field(text("title"))
        .field(relationship("topic", "topics"))
        .field(relationship("topics", "topics").has_many(true));
    let config = Config::new("secret", db)
        .collection(articles)
        .collection(topics)
        .collection(rooms);
    let mode = Start::Development(PushSchema::default());
    let cms = start_with(config, mode).await.unwrap();

    let mut topics = Vec::new();
    for title in ["hidden", "both", "shown", "none"] {
        let topic = create(&cms, "topics", document! { "title": title }).await;
        let room = document! { "title": title, "topic": topic.clone(), "topics": [topic.clone()] };
        create(&cms, "rooms", room).await;
        topics.push(topic);
    }
    let room = document! { "title": "empty", "topics": [topics[3].clone()] };
    create(&cms, "rooms", room).await;
    let mut ids = Vec::new();
    for (index, title) in ["hidden", "shown", "shown"].into_iter().enumerate() {
        let topics = &topics[index..(index + 2).min(3)];
        let mut article = document! { "title": title, "topics": topics };
        if has_text_ids {
            article.insert("id".into(), format!("a{index}").into());
        }
        ids.push(create(&cms, "articles", article).await);
    }

    let [hidden, one, two] = ids.as_slice() else {
        unreachable!()
    };
    let mut filters = vec![
        json!({ "exists": true }),
        json!({ "exists": false }),
        json!({ "greater_than": hidden }),
        json!({ "less_than": two }),
        json!({ "contains": one }),
    ];
    let words = [json!(null), json!("null"), json!("undefined"), json!("")];
    for value in ids.iter().chain(&words) {
        for operator in ["equals", "not_equals", "like", "not_like"] {
            filters.push(json!({ operator: value }));
        }
    }
    for operator in ["in", "not_in", "all"] {
        for value in ids.iter().chain(&words) {
            filters.push(json!({ operator: [value] }));
            filters.push(json!({ operator: [value, one] }));
            filters.push(json!({ operator: value }));
        }
        filters.push(json!({ operator: [hidden, one] }));
        filters.push(json!({ operator: [] }));
        filters.push(json!({ operator: "1,2" }));
        filters.push(json!({ operator: "a0,a1" }));
    }

    let mut answers = Vec::new();
    for filter in &filters {
        for (slug, path) in [
            ("topics", "articles"),
            ("rooms", "topic.articles"),
            ("rooms", "topics.articles"),
        ] {
            let answer = found(&cms, slug, &json!({ path: filter }), false).await;
            answers.push((slug, json!({ format!("{path}.id"): filter }), answer));
        }
    }
    let hidden = serde_json::from_value::<cargohold::Id>(hidden.clone()).unwrap();
    let deleted = cms.delete_by_id(DeleteById::new("articles", hidden).override_access(true));
    deleted.await.unwrap();
    let mut wrong = Vec::new();
    for (slug, filter, answer) in answers {
        let expected = found(&cms, slug, &filter, true).await;
        if answer != expected {
            wrong.push(format!("{filter}: {answer:?}, expected {expected:?}"));
        }
    }
    let _ = std::fs::remove_dir_all(&directory);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[tokio::test]
async fn hides_joined_documents_as_if_they_were_gone() {
    hides_documents_as_if_they_were_gone("numbers", false).await;
}

#[tokio::test]
async fn hides_joined_documents_with_text_ids_as_if_they_were_gone() {
    hides_documents_as_if_they_were_gone("texts", true).await;
}
