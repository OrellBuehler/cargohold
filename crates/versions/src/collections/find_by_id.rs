use cargohold_contracts::{
    Access, Document, Error, FindVersionById, HookOperation, Id, IdType, OperationArgs, Req, Result,
    Select, Where, db, field,
};
use cargohold_hooks::{after_operation, before_operation};
use http::StatusCode;

use super::{
    Collection,
    query::{Output, Versioned, select_parent},
};
use crate::{db_context, locale_of};

pub(super) fn is_missing(req: &Req, collection: &Collection, id: &Id) -> bool {
    let default_type = req.cms.db.default_id_type();
    let is_number = collection.custom_id_type.unwrap_or(default_type) == IdType::Number;
    matches!(id, Id::Text(id) if id.is_empty() || is_number && id == "NaN") || *id == Id::Number(0)
}

pub(super) async fn find_version_by_id(
    req: Req,
    collection: Collection,
    args: FindVersionById,
) -> Result<Option<Document>> {
    const OPERATION: HookOperation = HookOperation::FindVersionById;
    if is_missing(&req, &collection, &args.id) {
        return Err(Error::api(
            "Missing ID of version.",
            StatusCode::BAD_REQUEST,
        ));
    }
    if !collection.versions.is_enabled() {
        return if args.disable_errors {
            Ok(None)
        } else {
            Err(Error::not_found(&req.i18n))
        };
    }
    let override_access = args.override_access;
    let changed = before_operation(&req, &collection, OPERATION, override_access, args.clone());
    let operation_args = OperationArgs::from(changed.await?);

    let versioned = Versioned::new(&req, &collection, override_access);
    let select = versioned.select(args.select);
    let find = async |filter: Where, select: Option<Select>| {
        let query = db::Find {
            limit: Some(1),
            locale: locale_of(&req),
            pagination: false,
            select,
            filter,
            ..db::Find::new(collection.slug.as_str())
        };
        let page = req.cms.db.find_versions(&db_context(&req), query).await?;
        Ok::<_, Error>(page.docs.into_iter().next())
    };
    let by_id = field("id").equals(args.id.clone());

    let (with_parent, omits_parent) = match override_access {
        true => (select.clone(), false),
        false => select_parent(select.clone()),
    };
    let mut found = None;
    let is_inherited = !override_access && collection.access.read_versions.is_none();
    if is_inherited {
        let filter = versioned.without_trash(by_id.clone(), args.trash);
        found = find(filter, with_parent.clone()).await?;
    }
    let parent = found.as_ref().and_then(|version| version.get("parent"));
    let parent = parent.and_then(Id::from_value);
    let access = versioned
        .access_to(Some(args.id), parent, args.disable_errors)
        .await?;
    if access.is_denied() {
        return Ok(None);
    }
    let is_filtered = matches!(access, Access::Where(_));
    let filter = versioned.restrict(by_id, access);
    let filter = versioned.without_trash(filter, args.trash);
    if !is_inherited || is_filtered {
        found = find(filter.clone(), with_parent).await?;
    }
    let Some(version) = found else {
        return match (args.disable_errors, is_filtered) {
            (true, _) => Ok(None),
            (false, true) => Err(Error::forbidden(&req.i18n)),
            (false, false) => Err(Error::not_found(&req.i18n)),
        };
    };

    let output = Output {
        req: &req,
        collection: &collection,
        current_depth: args.current_depth,
        depth: args.depth,
        find_many: false,
        omits_parent,
        override_access,
        populate: args.populate,
        query: filter,
        select,
        show_hidden_fields: args.show_hidden_fields,
    };
    let version = output.finish(vec![version]).await?.pop();
    after_operation(
        &req,
        &collection,
        OPERATION,
        override_access,
        &operation_args,
        version.unwrap_or_default(),
    )
    .await
    .map(Some)
}
