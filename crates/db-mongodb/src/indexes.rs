use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use cargohold_contracts::Result;
use mongodb::{IndexModel, bson::Document, error::ErrorKind, options::IndexOptions};
use tokio::task::JoinSet;
use tracing::warn;

use crate::{access::Storage, schema::Index};

const NAMESPACE_EXISTS: i32 = 48;
const COLLECTIONS_AT_ONCE: usize = 10;

fn index_model(index: &Index) -> IndexModel {
    let mut options = IndexOptions::default();
    options.name = index.name.clone();
    options.unique = index.is_unique.then_some(true);
    options.sparse = index.is_sparse.then_some(true);
    options.partial_filter_expression = index.filter.clone();
    IndexModel::builder()
        .keys(index.keys.clone())
        .options(options)
        .build()
}

fn exists(error: &mongodb::error::Error) -> bool {
    matches!(&*error.kind, ErrorKind::Command(error) if error.code == NAMESPACE_EXISTS)
}

async fn create(
    storage: Arc<Storage>,
    name: String,
    indexes: Vec<Index>,
    is_new: bool,
) -> Result<()> {
    if is_new
        && let Err(error) = storage.database.create_collection(&name).await
        && !exists(&error)
    {
        return Err(error.into());
    }
    if indexes.is_empty() {
        return Ok(());
    }
    let collection = storage.database.collection::<Document>(&name);
    let all = indexes.iter().map(index_model);
    if collection.create_indexes(all).await.is_ok() {
        return Ok(());
    }
    let mut failure = None;
    for index in &indexes {
        if let Err(error) = collection.create_index(index_model(index)).await {
            warn!(
                "Could not create the index {} of {name}: {error}",
                index.keys
            );
            failure = Some(error);
        }
    }
    match failure {
        Some(error) => Err(error.into()),
        None => Ok(()),
    }
}

pub(crate) async fn prepare(storage: Arc<Storage>) -> Result<()> {
    let known = storage.database.list_collection_names().await?;
    let known: HashSet<String> = known.into_iter().collect();
    let mut collections: HashMap<String, Vec<Index>> = HashMap::new();
    for model in storage.models.all() {
        let indexes = collections.entry(model.collection.clone()).or_default();
        for index in &model.indexes {
            if !indexes.contains(index) {
                indexes.push(index.clone());
            }
        }
    }
    let mut running = JoinSet::new();
    let mut result = Ok(());
    for (name, indexes) in collections {
        if running.len() >= COLLECTIONS_AT_ONCE
            && let Some(done) = running.join_next().await
        {
            result = result.and(done?);
        }
        let is_new = !known.contains(&name);
        running.spawn(create(storage.clone(), name, indexes, is_new));
    }
    while let Some(done) = running.join_next().await {
        result = result.and(done?);
    }
    result
}
