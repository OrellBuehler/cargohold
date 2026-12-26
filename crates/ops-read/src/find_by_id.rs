use std::sync::Arc;

use cargohold_contracts::{
    Document, EntityConfig, Error, FindById, HookOperation, Id, IdType, OperationArgs, Req, Result,
    Select, SelectMode, db, field,
};
use cargohold_hooks::{after_operation, before_operation};
use cargohold_query::{
    Queried, QueryCheck, Scope, append_version, collection_version_fields, draft_select, select_for,
};

use crate::{
    DraftOf, ReadScope, db_context,
    find::has_drafts,
    locale_of,
    locks::add_lock_status,
    output::{Output, name_collection},
    replace_with_draft,
};

pub(crate) async fn find_by_id(req: Req, args: FindById) -> Result<Option<Document>> {
    const OPERATION: HookOperation = HookOperation::FindById;
    let collection = req.cms.collection(&args.collection)?.clone();
    let override_access = args.override_access;
    let args = before_operation(&req, &collection, OPERATION, override_access, args).await?;
    let operation_args = OperationArgs::from(args.clone());
    let override_access = args.override_access;
    let scope = ReadScope {
        req: &req,
        collection: &collection,
        override_access,
        trash: args.trash,
    };

    let select = select_for(&collection, HookOperation::Read, &req, args.select);
    let id = args.id;
    let access = scope.access(Some(id.clone()), args.disable_errors).await?;
    if access.is_denied() {
        return Ok(None);
    }
    let default_type = req.cms.db.default_id_type();
    let id_type = collection.custom_id_type.unwrap_or(default_type);
    let is_number = id_type == IdType::Number;
    if matches!(&id, Id::Text(id) if id.is_empty() || is_number && id == "NaN") {
        return Err(Error::not_found(&req.i18n));
    }

    let by_id = field("id").equals(id);
    let filter = scope.restrict(by_id.clone(), access.clone());
    let joins = scope.joins(args.joins).await?;
    let has_drafts = has_drafts(&collection);
    let queries_drafts = args.data.is_none() && args.draft && has_drafts;
    let mut query = filter.clone();
    if queries_drafts {
        query = append_version(filter.clone());
    }

    let context = db_context(&req);
    let locale = locale_of(&req);
    let find_one = db::FindOne {
        drafts_enabled: args.draft,
        joins: joins.clone(),
        locale: locale.clone(),
        select: stored_select(select.clone(), args.draft && has_drafts),
        filter,
        ..db::FindOne::new(collection.slug.as_str())
    };
    let found = if let Some(data) = args.data {
        Some(data)
    } else if queries_drafts {
        let by_parent = append_version(by_id);
        let fields = collection_version_fields(&req.cms.config, &collection);
        QueryCheck::new(&req, override_access)
            .with_access(&collection, access.clone())
            .filter(
                Scope::versions(Queried::Collection(&collection), &fields),
                by_parent.clone(),
            )
            .await?;
        let drafts = db::Find {
            joins,
            limit: Some(1),
            locale,
            pagination: false,
            select: draft_select(select.clone()),
            filter: query.clone(),
            ..db::Find::new(collection.slug.as_str())
        };
        let any_draft = db::Find {
            joins: None,
            select: Some(Select::include(["parent"])),
            filter: by_parent,
            ..drafts.clone()
        };
        let db = &req.cms.db;
        let page = db.query_drafts(&context, drafts).await?;
        match page.docs.into_iter().next() {
            Some(doc) => Some(doc),
            None if db.query_drafts(&context, any_draft).await?.docs.is_empty() => {
                query = find_one.filter.clone();
                db.find_one(&context, find_one).await?
            }
            None => None,
        }
    } else {
        req.cms.db.find_one(&context, find_one).await?
    };
    let Some(doc) = found else {
        return if args.disable_errors {
            Ok(None)
        } else {
            Err(Error::not_found(&req.i18n))
        };
    };

    let mut docs = [doc];
    name_collection(&collection, &mut docs);
    if args.include_lock_status {
        add_lock_status(&req, &collection, &mut docs, 1).await;
    }
    let [mut doc] = docs;
    if !queries_drafts && args.draft && has_drafts {
        let draft = DraftOf {
            entity: &EntityConfig::Collection(collection.clone()),
            doc: &doc,
            access: &access,
            version_id: None,
            select: select.as_ref(),
        };
        doc = replace_with_draft(&req, draft).await?;
    }

    let output = Output {
        req: &req,
        collection: &collection,
        current_depth: args.current_depth,
        depth: args.depth,
        draft: args.draft,
        find_many: false,
        flatten_locales: args.flatten_locales,
        override_access,
        populate: args.populate.map(Arc::new),
        query: Arc::new(query),
        select: select.map(Arc::new),
        show_hidden_fields: args.show_hidden_fields,
    };
    let doc = output.finish(vec![doc]).await?.pop().unwrap_or_default();
    after_operation(
        &req,
        &collection,
        OPERATION,
        override_access,
        &operation_args,
        doc,
    )
    .await
    .map(Some)
}

fn stored_select(select: Option<Select>, replaces_with_draft: bool) -> Option<Select> {
    let mut select = select?;
    if replaces_with_draft && select.mode() == SelectMode::Include {
        select.0.insert("createdAt".into(), true.into());
        select.0.insert("updatedAt".into(), true.into());
    }
    Some(select)
}
