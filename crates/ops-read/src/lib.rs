mod count;
mod drafts;
mod find;
mod find_by_id;
mod find_distinct;
mod locks;
mod output;

use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    Access, AccessArgs, Api, Count, DistinctPage, Document, Find, FindById, FindDistinct, Id,
    Joins, Page, ReadOperations, Req, Result, SanitizedCollection, TotalDocs, Where, db::DbContext,
    execute_access,
};
use cargohold_query::{exclude_trashed, joins_for, resolve_virtual_fields};

pub use drafts::{DraftOf, document_from_version, find_draft, replace_with_draft};

#[derive(Clone, Copy, Debug, Default)]
pub struct Reads;

#[async_trait]
impl ReadOperations for Reads {
    async fn find(&self, req: Req, args: Find) -> Result<Page> {
        find::find(req, args).await
    }

    async fn find_by_id(&self, req: Req, args: FindById) -> Result<Option<Document>> {
        find_by_id::find_by_id(req, args).await
    }

    async fn find_distinct(&self, req: Req, args: FindDistinct) -> Result<DistinctPage> {
        find_distinct::find_distinct(req, args).await
    }

    async fn count(&self, req: Req, args: Count) -> Result<TotalDocs> {
        count::count(req, args).await
    }
}

pub(crate) fn db_context(req: &Req) -> DbContext {
    DbContext {
        transaction: req.transaction.clone(),
        i18n: req.i18n.clone(),
    }
}

pub(crate) fn locale_of(req: &Req) -> Option<String> {
    req.locale.as_ref().map(|locale| locale.as_str().into())
}

pub(crate) struct ReadScope<'a> {
    pub req: &'a Req,
    pub collection: &'a Arc<SanitizedCollection>,
    pub override_access: bool,
    pub trash: bool,
}

impl ReadScope<'_> {
    pub async fn access(&self, id: Option<Id>, disable_errors: bool) -> Result<Access> {
        if self.override_access {
            return Ok(Access::Allow);
        }
        let args = AccessArgs {
            id,
            ..AccessArgs::new(self.req, &self.collection.slug)
        };
        execute_access(self.collection.access.read.as_ref(), args, disable_errors).await
    }

    pub fn with_virtual_fields(&self, filter: Where) -> Where {
        let fields = &self.collection.flattened_fields;
        resolve_virtual_fields(&self.req.cms.config, fields, filter)
    }

    pub fn restrict(&self, filter: Where, access: Access) -> Where {
        let filter = match access.filter() {
            Some(access) => filter.and(self.with_virtual_fields(access)),
            None => filter,
        };
        exclude_trashed(self.collection, self.trash, filter)
    }

    pub async fn joins(&self, joins: Option<Joins>) -> Result<Option<Joins>> {
        let joins = joins_for(self.req, self.collection, joins, self.override_access).await?;
        Ok(Some(match self.req.api {
            Api::GraphQL => Joins::Disabled,
            _ => joins,
        }))
    }
}
