use cargohold_contracts::{
    Document, DocumentExt, Error, Id, RemoveVersionFiles, Req, Result, SanitizedCollection, Value,
    db::{CreateVersion, DeleteVersions, Find, UpdateVersion},
    document, field, now_iso,
};
use cargohold_hooks::reject_write_in_validation;

use crate::{db_context, status::set_status_by_locale};

#[derive(Clone, Debug)]
pub struct SaveVersion {
    pub id: Id,
    pub doc_with_locales: Document,
    pub autosave: bool,
    pub draft: bool,
    pub is_restored: bool,
    pub unpublish: bool,
}

impl SaveVersion {
    pub fn new(id: impl Into<Id>, doc_with_locales: Document) -> Self {
        Self {
            id: id.into(),
            doc_with_locales,
            autosave: false,
            draft: false,
            is_restored: false,
            unpublish: false,
        }
    }
}

pub async fn save_version(
    req: &Req,
    collection: &SanitizedCollection,
    args: SaveVersion,
) -> Result<Document> {
    reject_write_in_validation(req)?;
    let SaveVersion {
        id,
        mut doc_with_locales,
        autosave,
        draft,
        is_restored,
        unpublish,
    } = args;
    let now = now_iso();
    if collection.timestamps && draft {
        doc_with_locales.insert("updatedAt".into(), now.as_str().into());
    }
    let versions = collection.versions.get();
    let drafts = versions.and_then(|versions| versions.drafts.get());
    set_status_by_locale(req, drafts, &mut doc_with_locales);

    if (unpublish || autosave)
        && let Some(latest) = nth_newest(req, collection, &id, 1).await?
        && (!autosave || latest.get("autosave") == Some(&Value::Bool(true)))
    {
        let update = UpdateVersion {
            id: latest.id(),
            ..UpdateVersion::new(
                collection.slug.as_str(),
                document! {
                    "createdAt": latest.get("createdAt"),
                    "latest": true,
                    "parent": id.clone(),
                    "updatedAt": now.as_str(),
                    "version": doc_with_locales.clone(),
                },
            )
        };
        let updated = match req.cms.db.update_version(&db_context(req), update).await {
            Ok(updated) => updated,
            Err(error) => {
                tracing::warn!(
                    "Updating the latest version of {id} in {} failed with {error}",
                    collection.slug
                );
                let newest = nth_newest(req, collection, &id, 1).await;
                newest
                    .ok()
                    .flatten()
                    .filter(|newest| is_newer(newest, &latest))
            }
        };
        if let Some(version) = updated {
            return saved_doc(version, id);
        }
    }

    let created_at = doc_with_locales.text("createdAt").map(Into::into);
    let create = CreateVersion {
        autosave,
        created_at: created_at
            .filter(|_| is_restored)
            .unwrap_or_else(|| now.clone()),
        updated_at: now,
        ..CreateVersion::new(collection.slug.as_str(), id.clone(), doc_with_locales)
    };
    let version = req.cms.db.create_version(&db_context(req), create).await?;
    if let Err(error) = delete_oldest(req, collection, &id, version.id()).await {
        tracing::error!(
            "Deleting old versions of {id} in {} failed with {error}",
            collection.slug
        );
    }
    saved_doc(version, id)
}

pub(crate) fn is_newer(version: &Document, than: &Document) -> bool {
    version.text("updatedAt") > than.text("updatedAt")
}

fn saved_doc(mut version: Document, id: Id) -> Result<Document> {
    let Some(Value::Object(mut doc)) = version.shift_remove("version") else {
        return Err(Error::internal(format!(
            "The saved version of the document with ID {id} has no content."
        )));
    };
    let parent = version.shift_remove("parent");
    doc.insert("id".into(), parent.unwrap_or_else(|| id.into()));
    Ok(doc)
}

async fn nth_newest(
    req: &Req,
    collection: &SanitizedCollection,
    id: &Id,
    page: i64,
) -> Result<Option<Document>> {
    let find = Find::new(collection.slug.as_str())
        .filter(field("parent").equals(id.clone()))
        .limit(1)
        .page(page)
        .pagination(false)
        .sort(["-updatedAt", "-id"]);
    let found = req.cms.db.find_versions(&db_context(req), find).await?;
    Ok(found.docs.into_iter().next())
}

async fn delete_oldest(
    req: &Req,
    collection: &SanitizedCollection,
    id: &Id,
    saved: Option<Id>,
) -> Result<()> {
    let max = match collection.versions.get() {
        Some(versions) if versions.max_per_doc > 0 => versions.max_per_doc,
        _ => return Ok(()),
    };
    let Some(oldest) = nth_newest(req, collection, id, max + 1).await? else {
        return Ok(());
    };
    let (Some(updated_at), Some(oldest_id)) = (oldest.get("updatedAt"), oldest.id()) else {
        return Ok(());
    };
    let is_old = field("updatedAt")
        .less_than(updated_at.clone())
        .or(field("id").equals(oldest_id));
    let mut filter = field("parent").equals(id.clone()).and(is_old);
    if let Some(saved) = saved {
        filter = filter.and(field("id").not_equals(saved));
    }
    let ctx = db_context(req);
    let slug = collection.slug.as_str();
    let mut contents = Vec::new();
    if collection.upload.is_enabled() {
        let find = Find::new(slug).filter(filter.clone()).limit(0);
        let found = req
            .cms
            .db
            .find_versions(&ctx, find.pagination(false))
            .await?;
        contents.extend(found.docs.into_iter().filter_map(content_of));
    }
    let delete = DeleteVersions::new(slug).filter(filter);
    req.cms.db.delete_versions(&ctx, delete).await?;
    if contents.is_empty() {
        return Ok(());
    }
    let remove = RemoveVersionFiles {
        collection: req.cms.collection(slug)?.clone(),
        versions: contents,
    };
    let files = &req.cms.operations.files;
    files.remove_version_files(req.clone(), remove).await
}

fn content_of(mut version: Document) -> Option<Document> {
    match version.shift_remove("version")? {
        Value::Object(content) => Some(content),
        _ => None,
    }
}
