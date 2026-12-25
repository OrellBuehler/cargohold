mod count;
mod files;
mod find;
mod find_by_id;
mod query;
mod restore;

use std::sync::Arc;

use async_trait::async_trait;
use cargohold_contracts::{
    CountVersions, Document, FindVersionById, FindVersions, Page, Req, RestoreVersion, Result,
    SanitizedCollection, TotalDocs, VersionOperations,
};
use cargohold_hooks::reject_write_in_validation;

pub use files::check_file_access;

type Collection = Arc<SanitizedCollection>;

#[derive(Clone, Copy, Debug, Default)]
pub struct Versions;

#[async_trait]
impl VersionOperations for Versions {
    async fn find_versions(&self, req: Req, args: FindVersions) -> Result<Page> {
        let collection = req.cms.collection(&args.collection)?.clone();
        find::find_versions(req, collection, args).await
    }

    async fn find_version_by_id(
        &self,
        req: Req,
        args: FindVersionById,
    ) -> Result<Option<Document>> {
        let collection = req.cms.collection(&args.collection)?.clone();
        find_by_id::find_version_by_id(req, collection, args).await
    }

    async fn count_versions(&self, req: Req, args: CountVersions) -> Result<TotalDocs> {
        let collection = req.cms.collection(&args.collection)?.clone();
        count::count_versions(req, collection, args).await
    }

    async fn restore_version(&self, req: Req, args: RestoreVersion) -> Result<Document> {
        reject_write_in_validation(&req)?;
        let collection = req.cms.collection(&args.collection)?.clone();
        if args.disable_transaction {
            return restore::restore_version(req, collection, args).await;
        }
        req.transaction(|req| restore::restore_version(req, collection, args))
            .await
    }
}
