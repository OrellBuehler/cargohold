use cargohold_contracts::{
    Id, Req, Result, SanitizedCollection, Value, Where,
    db::{DeleteMany, DeleteVersions},
    field,
};

use crate::db_context;

const PREFERENCES: &str = "payload-preferences";
const JOBS: &str = "payload-jobs";

fn values(ids: &[Id]) -> Vec<Value> {
    ids.iter().cloned().map(Value::from).collect()
}

pub(crate) async fn delete_versions(
    req: &Req,
    collection: &SanitizedCollection,
    ids: &[Id],
) -> Result<()> {
    let Some(versions) = collection.versions.get() else {
        return Ok(());
    };
    let filter = field("parent").is_in(values(ids));
    let args = DeleteVersions::new(collection.slug.as_str()).filter(filter);
    req.cms.db.delete_versions(&db_context(req), args).await?;

    let schedules_publish = versions
        .drafts
        .get()
        .is_some_and(|drafts| drafts.schedule_publish.is_enabled());
    if !schedules_publish || req.cms.config.collection(JOBS).is_none() {
        return Ok(());
    }
    let documents = ids
        .iter()
        .map(|id| field("input.doc.value").equals(id.clone()));
    let filter = Where::all_of([
        field("completedAt").exists(false),
        field("processingUntil").exists(false),
        Where::any_of(documents),
        field("input.doc.relationTo").equals(collection.slug.as_str()),
        field("taskSlug").equals("schedulePublish"),
    ]);
    let args = DeleteMany::new(JOBS).filter(filter);
    req.cms.db.delete_many(&db_context(req), args).await
}

pub(crate) async fn delete_preferences(
    req: &Req,
    collection: &SanitizedCollection,
    ids: &[Id],
) -> Result<()> {
    if req.cms.config.collection(PREFERENCES).is_none() {
        return Ok(());
    }
    let keys: Vec<Value> = ids
        .iter()
        .map(|id| format!("collection-{}-{id}", collection.slug).into())
        .collect();
    let mut filter = field("key").is_in(keys);
    if collection.auth.is_enabled() {
        let own = field("user.value")
            .is_in(values(ids))
            .and(field("user.relationTo").equals(collection.slug.as_str()));
        filter = own.or(filter);
    }
    let args = DeleteMany::new(PREFERENCES).filter(filter);
    req.cms.db.delete_many(&db_context(req), args).await
}
