#![allow(dead_code)]

use cargohold::{Cms, Config, Document as Data, Start, db::DbContext, start_with};
use cargohold_db_mongodb::{MongoDb, mongodb};
use mongodb::{
    Client, Database,
    bson::{Document, doc},
};

pub async fn with_url<F: Future<Output = ()>>(
    name: &str,
    test: impl FnOnce(String, Database) -> F,
) {
    let url = std::env::var("MONGODB_URL").expect("MONGODB_URL points to a MongoDB replica set");
    let _ = rustls_graviola::default_provider().install_default();
    let client = Client::with_uri_str(&url).await.unwrap();
    let database = client.database(&format!("cargohold_storage_{name}"));
    database.drop().await.unwrap();
    let (server, options) = url.split_once("/?").unwrap();
    let url = format!("{server}/{}?{options}", database.name());
    test(url, database.clone()).await;
    database.drop().await.unwrap();
}

pub async fn with_database<F: Future<Output = ()>>(
    name: &str,
    test: impl FnOnce(MongoDb, Database) -> F,
) {
    with_url(name, async |url, database| {
        test(mongodb(url).ensure_indexes(true), database).await;
    })
    .await;
}

pub async fn start(config: Config) -> Cms {
    start_with(config, Start::Command).await.unwrap()
}

pub async fn stored(database: &Database, collection: &str) -> Vec<Document> {
    let collection = database.collection::<Document>(collection);
    let mut found = collection
        .find(doc! {})
        .sort(doc! { "_id": 1 })
        .await
        .unwrap();
    let mut documents = Vec::new();
    while found.advance().await.unwrap() {
        documents.push(found.deserialize_current().unwrap());
    }
    documents
}

pub async fn insert(database: &Database, collection: &str, documents: Vec<Document>) {
    let collection = database.collection::<Document>(collection);
    collection.insert_many(documents).await.unwrap();
}

pub async fn indexes(database: &Database, collection: &str) -> Vec<String> {
    let collection = database.collection::<Document>(collection);
    let mut names = collection.list_index_names().await.unwrap();
    names.sort();
    names
}

pub async fn create(cms: &Cms, ctx: &DbContext, collection: &str, data: Data) -> Data {
    let create = cargohold::db::Create::new(collection, data);
    cms.db.create(ctx, create).await.unwrap()
}
