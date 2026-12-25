use cargohold_contracts::{
    Access, Document, DocumentExt, Error, Id, Req, Result, Select, Value, Where, db, document,
    field, now_iso,
};
use cargohold_query::{append_global_version, draft_select};

use super::{Global, db_context, drafts};
use crate::{save::is_newer, status::set_status_by_locale};

pub(super) struct Latest {
    pub doc: Document,
    pub is_stored: bool,
    pub can_access_stored: bool,
    pub has_version: bool,
    pub can_access_version: bool,
}

pub(super) async fn find_version(
    req: &Req,
    global: &Global,
    locale: Option<String>,
    filter: Where,
) -> Result<Option<Document>> {
    let query = db::FindGlobalVersions {
        limit: Some(1),
        locale,
        pagination: false,
        filter,
        ..db::FindGlobalVersions::new(global.slug.as_str())
    };
    let db = &req.cms.db;
    let page = db.find_global_versions(&db_context(req), query).await?;
    Ok(page.docs.into_iter().next())
}

pub(super) async fn read_stored(
    req: &Req,
    global: &Global,
    locale: Option<String>,
    filter: Where,
) -> Result<Document> {
    let query = db::FindGlobal {
        locale,
        filter,
        ..db::FindGlobal::new(global.slug.as_str())
    };
    let doc = req.cms.db.find_global(&db_context(req), query).await?;
    Ok(doc.unwrap_or_default())
}

pub(super) async fn latest(
    req: &Req,
    global: &Global,
    locale: Option<String>,
    access: &Access,
) -> Result<Latest> {
    let stored = |filter: Where| read_stored(req, global, locale.clone(), filter);
    let is_latest = || field("latest").equals(true);
    let access = match access {
        Access::Where(filter) => Some(filter.clone()),
        Access::Allow | Access::Deny => None,
    };

    let mut version = None;
    if drafts(global).is_some() {
        version = find_version(req, global, locale.clone(), is_latest()).await?;
    }
    let has_version = version.is_some();
    let doc = stored(access.clone().unwrap_or_default()).await?;
    let can_access_stored = !doc.is_empty();
    let mut is_stored = can_access_stored;
    if let Some(access) = access {
        is_stored = !stored(Where::default()).await?.is_empty();
        if let Some(id) = version.as_ref().and_then(Document::id) {
            let filter = append_global_version(access)
                .and(field("id").equals(id))
                .and(is_latest());
            version = find_version(req, global, locale.clone(), filter).await?;
        }
    }
    let can_access_version = version.is_some();
    let doc = if has_version {
        version.map_or_else(Document::new, newest_content)
    } else {
        doc
    };
    Ok(Latest {
        doc,
        is_stored,
        can_access_stored,
        has_version,
        can_access_version,
    })
}

fn newest_content(mut version: Document) -> Document {
    let Some(Value::Object(mut doc)) = version.shift_remove("version") else {
        return Document::new();
    };
    for name in ["createdAt", "updatedAt"] {
        if doc.get(name).is_none_or(Value::is_null)
            && let Some(time) = version.shift_remove(name)
        {
            doc.insert(name.into(), time);
        }
    }
    doc
}

pub(super) struct Save<'a> {
    pub doc: Document,
    pub autosave: bool,
    pub draft: bool,
    pub is_restored: bool,
    pub unpublish: bool,
    pub select: Option<&'a Select>,
}

pub(super) async fn save(req: &Req, global: &Global, args: Save<'_>) -> Result<Document> {
    let Save {
        mut doc,
        autosave,
        draft,
        is_restored,
        unpublish,
        select,
    } = args;
    let db = &req.cms.db;
    let ctx = db_context(req);
    let now = now_iso();
    if draft {
        doc.insert("updatedAt".into(), now.as_str().into());
    }
    set_status_by_locale(req, drafts(global), &mut doc);

    if (unpublish || autosave)
        && let Some(latest) = nth_newest(req, global, 1).await?
        && (!autosave || latest.get("autosave") == Some(&Value::Bool(true)))
    {
        let changes = document! {
            "createdAt": latest.get("createdAt"),
            "latest": true,
            "updatedAt": now.as_str(),
            "version": doc.clone(),
        };
        let update = db::UpdateGlobalVersion {
            id: latest.id(),
            ..db::UpdateGlobalVersion::new(global.slug.as_str(), changes)
        };
        let updated = match db.update_global_version(&ctx, update).await {
            Ok(updated) => updated,
            Err(error) => {
                let slug = &global.slug;
                tracing::warn!("Updating the latest version of {slug} failed with {error}");
                let newest = nth_newest(req, global, 1).await;
                newest
                    .ok()
                    .flatten()
                    .filter(|newest| is_newer(newest, &latest))
            }
        };
        if let Some(version) = updated {
            return content(global, version);
        }
    }

    let created_at = doc.text("createdAt").map(Into::into);
    let create = db::CreateGlobalVersion {
        autosave,
        created_at: created_at
            .filter(|_| is_restored)
            .unwrap_or_else(|| now.clone()),
        select: draft_select(select.cloned()),
        updated_at: now,
        ..db::CreateGlobalVersion::new(global.slug.as_str(), doc)
    };
    let version = db.create_global_version(&ctx, create).await?;
    if let Err(error) = delete_oldest(req, global, version.id()).await {
        let slug = &global.slug;
        tracing::error!("Deleting old versions of {slug} failed with {error}");
    }
    content(global, version)
}

fn content(global: &Global, mut version: Document) -> Result<Document> {
    let Some(Value::Object(mut doc)) = version.shift_remove("version") else {
        return Err(Error::internal(format!(
            "The saved version of the global {} has no content.",
            global.slug
        )));
    };
    doc.shift_remove("id");
    Ok(doc)
}

async fn nth_newest(req: &Req, global: &Global, page: i64) -> Result<Option<Document>> {
    let query = db::FindGlobalVersions::new(global.slug.as_str())
        .limit(1)
        .page(page)
        .pagination(false)
        .sort(["-updatedAt", "-id"]);
    let db = &req.cms.db;
    let found = db.find_global_versions(&db_context(req), query).await?;
    Ok(found.docs.into_iter().next())
}

async fn delete_oldest(req: &Req, global: &Global, saved: Option<Id>) -> Result<()> {
    let max = global.versions.get().map_or(0, |versions| versions.max);
    let (Some(saved), true) = (saved, max > 0) else {
        return Ok(());
    };
    let Some(oldest) = nth_newest(req, global, max + 1).await? else {
        return Ok(());
    };
    let (Some(id), Some(updated_at)) = (oldest.id(), oldest.get("updatedAt")) else {
        return Ok(());
    };
    let filter = field("updatedAt")
        .less_than(updated_at.clone())
        .or(field("id").equals(id))
        .and(field("id").not_equals(saved));
    let delete = db::DeleteGlobalVersions::new(global.slug.as_str()).filter(filter);
    let db = &req.cms.db;
    db.delete_global_versions(&db_context(req), delete).await
}
