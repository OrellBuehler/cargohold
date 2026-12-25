use cargohold_contracts::{
    CollectionPermissions, CountGlobalVersions, CountVersions, Document, Drafts, EntityConfig,
    Field, FieldKind, Find, FindGlobal, FindGlobalVersions, FindVersions, Id, Permitted, Req,
    Result, Select, Toggle, Value, Where, db::Count, db::DbContext, field, now_iso,
};

use crate::{
    document::permissions::is_permitted,
    entity,
    locking::{LOCKS, before_now, lock_duration},
};

#[derive(Default)]
pub(crate) struct LockHolder {
    pub(crate) editor: Option<Value>,
    pub(crate) is_locked: bool,
    pub(crate) last_update: Option<i64>,
}

pub(crate) async fn lock_holder(
    req: &Req,
    entity: &EntityConfig,
    id: Option<&Id>,
) -> Result<LockHolder> {
    let is_disabled = match entity {
        EntityConfig::Collection(collection) => {
            id.is_none() || matches!(collection.lock_documents, Toggle::Disabled)
        }
        EntityConfig::Global(global) => matches!(global.lock_documents, Toggle::Disabled),
    };
    if is_disabled || req.cms.config.collection(LOCKS).is_none() {
        return Ok(LockHolder::default());
    }
    let expiry = before_now(lock_duration(entity));
    let mut filters = vec![field("updatedAt").greater_than(expiry)];
    match (entity, id) {
        (EntityConfig::Collection(collection), Some(id)) => {
            filters.push(field("document.value").equals(id.clone()));
            filters.push(field("document.relationTo").equals(collection.slug.as_str()));
        }
        _ => filters.push(field("globalSlug").equals(entity.slug())),
    }
    let find = Find::new(LOCKS)
        .depth(1)
        .limit(1)
        .pagination(false)
        .filter(Where::all_of(filters));
    let found = req.cms.operations.read.find(req.clone(), find).await?;
    let Some(lock) = found.docs.into_iter().next() else {
        return Ok(LockHolder::default());
    };
    let editor = lock.get("user").and_then(|user| user.get("value")).cloned();
    let editor_id = editor.as_ref().map(|user| user.get("id").unwrap_or(user));
    if editor_id == req.user.as_ref().and_then(|user| user.get("id")) {
        return Ok(LockHolder::default());
    }
    let updated = lock.get("updatedAt").and_then(Value::as_str);
    Ok(LockHolder {
        last_update: updated.and_then(crate::date::milliseconds),
        editor,
        is_locked: true,
    })
}

#[derive(Default)]
pub(crate) struct VersionState {
    pub(crate) has_published: bool,
    pub(crate) is_autosaved: bool,
    pub(crate) unpublished: i64,
    pub(crate) total: i64,
}

pub(crate) fn drafts(entity: &EntityConfig) -> Option<&Drafts> {
    match entity {
        EntityConfig::Collection(collection) => collection.versions.get()?.drafts.get(),
        EntityConfig::Global(global) => global.versions.get()?.drafts.get(),
    }
}

pub(crate) fn has_versions(entity: &EntityConfig) -> bool {
    match entity {
        EntityConfig::Collection(collection) => collection.versions.is_enabled(),
        EntityConfig::Global(global) => global.versions.is_enabled(),
    }
}

fn has_localized(req: &Req, fields: &[Field]) -> bool {
    fields.iter().any(|field| {
        if field.localized {
            return true;
        }
        match &field.kind {
            FieldKind::Tabs(tabs) => tabs
                .tabs
                .iter()
                .any(|tab| tab.localized || has_localized(req, tab.fields())),
            FieldKind::Blocks(blocks) => blocks.blocks.iter().any(|block| match block {
                cargohold_contracts::BlockRef::Block(block) => has_localized(req, &block.fields),
                cargohold_contracts::BlockRef::Slug(slug) => {
                    let block = req.cms.config.block(slug);
                    block.is_some_and(|block| has_localized(req, &block.block.fields))
                }
            }),
            _ => has_localized(req, field.fields()),
        }
    })
}

fn is_autosaved(versions: &[Document]) -> bool {
    let autosave = versions.first().and_then(|version| version.get("autosave"));
    autosave.is_some_and(|autosave| autosave == true)
}

fn drafts_after(updated: &str) -> [Where; 2] {
    [
        field("version._status").equals("draft"),
        field("updatedAt").greater_than(updated),
    ]
}

pub(crate) async fn versions(
    req: &Req,
    entity: &EntityConfig,
    id: Option<&Id>,
    doc: Option<&Document>,
    permissions: Option<&CollectionPermissions>,
) -> Result<VersionState> {
    let text = |doc: &Document, key: &str| doc.get(key)?.as_str().map(str::to_owned);
    let status = doc.and_then(|doc| text(doc, "_status"));
    let drafts = drafts(entity);
    let access = permissions.map(|permissions| &permissions.read_versions);
    let access = access.filter(|access| has_versions(entity) && is_permitted(access));
    let mut state = VersionState::default();
    let Some(access) = access else {
        let is_localized = drafts.is_some()
            && req.cms.config.localization.is_some()
            && has_localized(req, entity.fields());
        state.has_published = if is_localized {
            status.as_deref() == Some("published")
        } else {
            status.as_deref() != Some("draft")
        };
        return Ok(state);
    };
    let readable = |filters: Vec<Where>| {
        let access = match access {
            Permitted::Where(filter) => Some(filter.clone()),
            _ => None,
        };
        Where::all_of(filters.into_iter().chain(access))
    };
    let operations = &req.cms.operations;
    let is_published = status.as_deref() == Some("published");
    let updated = doc.and_then(|doc| text(doc, "updatedAt"));
    let has_autosave = drafts.is_some_and(|drafts| drafts.autosave.is_enabled());
    match entity {
        EntityConfig::Collection(collection) => {
            let slug = collection.slug.as_str();
            let Some(id) = id else {
                return Ok(state);
            };
            let of_doc = || field("parent").equals(id.clone());
            if drafts.is_some() {
                let mut published = is_published.then_some(updated).flatten();
                state.has_published = is_published;
                if !is_published {
                    let find = Find::new(slug)
                        .depth(0)
                        .limit(1)
                        .pagination(false)
                        .override_access(true)
                        .select(Select::include(["updatedAt"]))
                        .filter(Where::all_of([
                            field("_status").equals("published"),
                            field("id").equals(id.clone()),
                        ]));
                    let found = operations.read.find(req.clone(), find).await?;
                    if let Some(doc) = found.docs.first() {
                        state.has_published = true;
                        published = text(doc, "updatedAt");
                    }
                }
                if has_autosave {
                    let find = FindVersions::new(slug)
                        .depth(0)
                        .limit(1)
                        .override_access(true)
                        .select(Select::include(["autosave"]))
                        .filter(readable(vec![of_doc()]));
                    let found = operations.versions.find_versions(req.clone(), find).await?;
                    state.is_autosaved = is_autosaved(&found.docs);
                }
                if let Some(published) = published {
                    let filters = drafts_after(&published).into_iter().chain([of_doc()]);
                    let count = CountVersions::new(slug)
                        .override_access(true)
                        .filter(readable(filters.collect()));
                    let counted = operations
                        .versions
                        .count_versions(req.clone(), count)
                        .await?;
                    state.unpublished = counted.total_docs;
                }
            }
            let count = CountVersions::new(slug)
                .override_access(true)
                .filter(readable(vec![of_doc()]));
            let counted = operations
                .versions
                .count_versions(req.clone(), count)
                .await?;
            state.total = counted.total_docs;
        }
        EntityConfig::Global(global) => {
            let slug = global.slug.as_str();
            if drafts.is_some() {
                let mut published = updated;
                state.has_published = is_published;
                if !is_published {
                    let find = FindGlobal::new(slug)
                        .depth(0)
                        .override_access(true)
                        .select(Select::include(["_status", "updatedAt"]));
                    let found = operations.globals.find_global(req.clone(), find).await?;
                    let status = found.as_ref().and_then(|doc| text(doc, "_status"));
                    state.has_published = status.as_deref() == Some("published");
                    published = found.as_ref().and_then(|doc| text(doc, "updatedAt"));
                }
                if has_autosave {
                    let find = FindGlobalVersions::new(slug)
                        .limit(1)
                        .override_access(true)
                        .select(Select::include(["autosave"]));
                    let found = operations
                        .globals
                        .find_global_versions(req.clone(), find)
                        .await?;
                    state.is_autosaved = is_autosaved(&found.docs);
                }
                if let Some(published) = published {
                    let count = CountGlobalVersions::new(slug)
                        .override_access(true)
                        .filter(readable(drafts_after(&published).into()));
                    let counted = operations
                        .globals
                        .count_global_versions(req.clone(), count)
                        .await?;
                    state.unpublished = counted.total_docs;
                }
            }
            let count = CountGlobalVersions::new(slug).override_access(true);
            let counted = operations
                .globals
                .count_global_versions(req.clone(), count)
                .await?;
            state.total = counted.total_docs;
        }
    }
    Ok(state)
}

pub(crate) fn upcoming_schedule(entity: &EntityConfig, id: Option<&Id>) -> Where {
    let mut filters = vec![
        field("taskSlug").equals("schedulePublish"),
        field("waitUntil").greater_than(now_iso()),
    ];
    match entity {
        EntityConfig::Collection(collection) => {
            let id = id.map(Id::to_string).unwrap_or_default();
            filters.push(field("input.doc.value").equals(id));
            filters.push(field("input.doc.relationTo").equals(collection.slug.as_str()));
        }
        EntityConfig::Global(global) => {
            filters.push(field("input.global").equals(global.slug.as_str()));
        }
    }
    Where::all_of(filters)
}

pub(crate) async fn is_scheduled(
    req: &Req,
    entity: &EntityConfig,
    id: Option<&Id>,
    can_publish: bool,
) -> bool {
    let is_enabled = drafts(entity).is_some_and(|drafts| drafts.schedule_publish.is_enabled());
    if !is_enabled || !can_publish || (id.is_none() && entity::collection(entity).is_some()) {
        return false;
    }
    let context = DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    };
    let count = Count::new("payload-jobs").filter(upcoming_schedule(entity, id));
    let counted = req.cms.db.count(&context, count).await;
    counted.is_ok_and(|counted| counted.total_docs > 0)
}
