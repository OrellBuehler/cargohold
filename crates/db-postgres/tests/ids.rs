mod common;

use cargohold::{
    Cms, Collection, Config, Document, Id, Value, array,
    db::{Create, DbContext, Find, FindOne},
    document, field, relationship, text,
};
use cargohold_db_postgres::IdColumn;
use common::{start_app, with_database};

async fn create(cms: &Cms, collection: &str, data: Document) -> Document {
    let args = Create::new(collection, data);
    cms.db.create(&DbContext::default(), args).await.unwrap()
}

fn is_uuid(id: &Value, version: &str) -> bool {
    let parts: Vec<_> = id.as_str().unwrap().split('-').collect();
    let is_hex = |part: &&str| part.chars().all(|digit| digit.is_ascii_hexdigit());
    let lengths: Vec<_> = parts.iter().map(|part| part.len()).collect();
    lengths == [8, 4, 4, 4, 12]
        && parts.iter().all(is_hex)
        && parts[2].starts_with(version)
        && parts[3].starts_with(['8', '9', 'a', 'b'])
}

fn stores_documents(name: &str, column: IdColumn, version: &'static str) {
    with_database(name, async |db| {
        let categories = Collection::new("categories")
            .versions(false)
            .field(text("name"));
        let articles = Collection::new("articles")
            .versions(false)
            .field(text("title"))
            .field(relationship("category", "categories"))
            .field(relationship("related", ["categories", "articles"]).has_many(true))
            .field(array("notes").field(text("note")));
        let config = Config::new("secret", db.id_type(column))
            .collection(categories)
            .collection(articles);
        let cms = start_app(config).await.unwrap();
        let ctx = DbContext::default();

        let mut ids = Vec::new();
        for _ in 0..50 {
            let category = create(&cms, "categories", document! { "name": "news" }).await;
            assert!(is_uuid(&category["id"], version), "{}", category["id"]);
            ids.push(category["id"].as_str().unwrap().to_string());
        }
        assert_eq!(ids.is_sorted(), column == IdColumn::UuidV7);

        let related = cargohold::json!([{ "relationTo": "categories", "value": ids[1] }]);
        let article = document! {
            "title": "first",
            "category": ids[0].clone(),
            "related": related.clone(),
            "notes": [{ "id": "row", "note": "one" }],
        };
        let article = create(&cms, "articles", article).await;
        let id: Id = serde_json::from_value(article["id"].clone()).unwrap();
        let by_id = FindOne::new("articles").filter(field("id").equals(id));
        let found = cms.db.find_one(&ctx, by_id).await.unwrap().unwrap();
        assert_eq!(found["category"], ids[0]);
        assert_eq!(found["related"], related);
        assert_eq!(found["notes"][0]["note"], "one");

        for (path, id) in [
            ("category", &ids[0]),
            ("related.value", &ids[1]),
            ("category.id", &ids[0]),
        ] {
            let by_category = Find::new("articles").filter(field(path).equals(id.as_str()));
            let found = cms.db.find(&ctx, by_category).await.unwrap();
            assert_eq!(found.docs.len(), 1, "{path}");
        }
        let unknown = Find::new("articles").filter(field("id").equals("no uuid"));
        assert!(cms.db.find(&ctx, unknown).await.unwrap().docs.is_empty());
    });
}

#[test]
fn stores_documents_with_random_uuids() {
    stores_documents("uuid_v4", IdColumn::Uuid, "4");
}

#[test]
fn stores_documents_with_uuids_in_order() {
    stores_documents("uuid_v7", IdColumn::UuidV7, "7");
}
