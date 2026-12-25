use cargohold_contracts::{
    Access, Document, Drafts, EntityConfig, Id, Locale, Req, Result, Select, Sort, Value, Where,
    db, field,
};
use cargohold_query::{append_version, draft_select, resolve_virtual_fields};

use crate::{db_context, locale_of};

#[derive(Clone, Copy, Debug)]
pub struct DraftOf<'a> {
    pub entity: &'a EntityConfig,
    pub doc: &'a Document,
    pub access: &'a Access,
    pub version_id: Option<&'a Id>,
    pub select: Option<&'a Select>,
}

impl DraftOf<'_> {
    fn drafts(&self) -> Option<&Drafts> {
        match self.entity {
            EntityConfig::Collection(collection) => collection.versions.get()?.drafts.get(),
            EntityConfig::Global(global) => global.versions.get()?.drafts.get(),
        }
    }

    fn is_draft(&self, req: &Req) -> Where {
        let status = |path: &str| field(path).equals("draft");
        let localizes_status = self.drafts().is_some_and(|drafts| drafts.localize_status);
        match (&req.locale, &req.cms.config.localization) {
            (Some(Locale::All), Some(localization)) if localizes_status => {
                let locales = localization.locales.iter();
                Where::any_of(
                    locales.map(|locale| status(&format!("version._status.{}", locale.code))),
                )
            }
            (Some(locale), _) if localizes_status => {
                status(&format!("version._status.{}", locale.as_str()))
            }
            _ => status("version._status"),
        }
    }

    fn filter(&self, req: &Req) -> Where {
        let mut filter = self.is_draft(req);
        if matches!(self.entity, EntityConfig::Collection(_)) {
            let id = self.doc.get("id").cloned().unwrap_or(Value::Null);
            filter = filter.and(field("parent").equals(id));
        }
        if let Some(id) = self.version_id {
            filter = filter.and(field("id").equals(id.clone()));
        }
        let time = |name: &str| self.doc.get(name).filter(|time| !time.is_null());
        if let (Some(_), Some(updated_at)) = (time("createdAt"), time("updatedAt")) {
            let is_newer = field("updatedAt").greater_than(updated_at.clone());
            filter = filter.and(is_newer.or(field("latest").equals(true)));
        }
        match self.access.clone().filter() {
            Some(access) => {
                let fields = self.entity.flattened_fields();
                let access = resolve_virtual_fields(&req.cms.config, fields, access);
                filter.and(append_version(access))
            }
            None => filter,
        }
    }
}

fn newest() -> Sort {
    Sort(vec!["-updatedAt".into(), "-id".into()])
}

pub async fn find_draft(req: &Req, draft: DraftOf<'_>) -> Result<Option<Document>> {
    let db = &req.cms.db;
    let context = db_context(req);
    let filter = draft.filter(req);
    let select = draft_select(draft.select.cloned());
    let locale = locale_of(req);
    let page = match draft.entity {
        EntityConfig::Collection(collection) => {
            let query = db::Find {
                limit: Some(1),
                locale,
                pagination: false,
                select,
                sort: Some(newest()),
                filter,
                ..db::Find::new(collection.slug.as_str())
            };
            db.find_versions(&context, query).await?
        }
        EntityConfig::Global(global) => {
            let query = db::FindGlobalVersions {
                limit: Some(1),
                locale,
                pagination: false,
                select,
                sort: Some(newest()),
                filter,
                ..db::FindGlobalVersions::new(global.slug.as_str())
            };
            db.find_global_versions(&context, query).await?
        }
    };
    Ok(page.docs.into_iter().next())
}

pub fn document_from_version(doc: &Document, mut version: Document) -> Document {
    let mut draft = match version.shift_remove("version") {
        Some(Value::Object(draft)) => draft,
        _ => Document::new(),
    };
    for name in ["globalType", "id"] {
        if let Some(value) = doc.get(name) {
            draft.insert(name.into(), value.clone());
        }
    }
    draft
}

pub async fn replace_with_draft(req: &Req, draft: DraftOf<'_>) -> Result<Document> {
    Ok(match find_draft(req, draft).await? {
        Some(version) => document_from_version(draft.doc, version),
        None => draft.doc.clone(),
    })
}
