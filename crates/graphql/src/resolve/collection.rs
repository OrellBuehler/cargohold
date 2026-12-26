use cargohold_contracts::{
    Count, Create, DeleteById, Document, DocumentPermission, Duplicate, Find, FindById,
    FindVersionById, FindVersions, RenameFile, Req, RestoreVersion, Result, SanitizedCollection,
    Select, UpdateById, Validate, Value,
};

use super::{Args, CollectionOperation as Operation, page, to_value};
use crate::execute::Execution;

fn found(document: Option<Document>) -> Value {
    document.map_or(Value::Null, Value::Object)
}

impl Execution<'_> {
    pub(super) async fn collection(
        &self,
        req: &Req,
        collection: &SanitizedCollection,
        operation: Operation,
        args: Args<'_>,
        select: impl Fn() -> Option<Select>,
    ) -> Result<Value> {
        let slug = collection.slug.as_str();
        let operations = &req.cms.operations;
        let write = &operations.write;
        let versions = &operations.versions;
        let draft = args.is_on("draft");
        let trash = args.is_on("trash");
        let (is_paginated, limit) = args.paging(req);
        let req = req.clone();
        Ok(match operation {
            Operation::Count => {
                let args = Count::new(slug).trash(trash).filter(args.filter());
                to_value(&operations.read.count(req, args).await?)?
            }
            Operation::Create => {
                let args = Create::new(slug, args.data().unwrap_or_default())
                    .depth(0)
                    .draft(draft);
                write.create(req, args).await?.into()
            }
            Operation::Delete => {
                let args = DeleteById::new(slug, args.id()).depth(0).trash(trash);
                write.delete_by_id(req, args).await?.into()
            }
            Operation::DocAccess => {
                let mut permission = DocumentPermission::new(slug);
                permission.id = args.optional_id();
                let auth = &operations.auth;
                to_value(&auth.document_permissions(req, permission).await?)?
            }
            Operation::Duplicate => {
                let args = Duplicate::new(slug, args.id())
                    .data(args.data().unwrap_or_default())
                    .depth(0)
                    .draft(draft);
                write.duplicate(req, args).await?.into()
            }
            Operation::Find => {
                let mut find = Find::new(slug)
                    .depth(0)
                    .draft(draft)
                    .pagination(is_paginated)
                    .trash(trash)
                    .filter(args.filter());
                find.limit = limit;
                find.page = args.number("page");
                find.select = select();
                find.sort = args.sort();
                page(operations.read.find(req, find).await?)?
            }
            Operation::FindById => {
                let mut find = FindById::new(slug, args.id())
                    .depth(0)
                    .draft(draft)
                    .trash(trash);
                find.select = select();
                found(operations.read.find_by_id(req, find).await?)
            }
            Operation::FindVersionById => {
                let mut find = FindVersionById::new(slug, args.id()).depth(0).trash(trash);
                find.select = select();
                found(versions.find_version_by_id(req, find).await?)
            }
            Operation::FindVersions => {
                let mut find = FindVersions::new(slug)
                    .depth(0)
                    .pagination(is_paginated)
                    .trash(trash)
                    .filter(args.filter());
                find.limit = limit;
                find.page = args.number("page");
                find.select = select();
                find.sort = args.sort();
                page(versions.find_versions(req, find).await?)?
            }
            Operation::RenameFile => {
                let filename = args.text("filename").unwrap_or_default();
                let args = RenameFile::new(slug, args.id(), filename).draft(draft);
                write.rename_file(req, args).await?.into()
            }
            Operation::RestoreVersion => {
                let args = RestoreVersion::new(slug, args.id()).depth(0).draft(draft);
                versions.restore_version(req, args).await?.into()
            }
            Operation::Update => {
                let data = args.data().unwrap_or_default();
                let args = UpdateById::new(slug, args.id(), data)
                    .autosave(args.is_on("autosave"))
                    .depth(0)
                    .draft(draft)
                    .trash(trash);
                write.update_by_id(req, args).await?.into()
            }
            Operation::Validate => {
                let id = args.optional_id();
                let mut validate = Validate::new(slug).draft(draft);
                validate.data = args.data().or_else(|| id.is_none().then(Document::new));
                validate.locales = args.locales(&req);
                validate.id = id;
                to_value(&write.validate(req, validate).await?)?
            }
            Operation::ForgotPassword
            | Operation::Initialized
            | Operation::Login
            | Operation::Logout
            | Operation::Me
            | Operation::RefreshToken
            | Operation::ResetPassword
            | Operation::Unlock
            | Operation::VerifyEmail => self.auth(req, collection, operation, args).await?,
        })
    }
}
