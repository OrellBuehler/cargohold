use cargohold_contracts::{
    Access, Document, Error, FindVersionById, HookOperation, Id, OperationArgs, Req, Result,
    Select, SelectMode, Value, Where, db, field,
};
use cargohold_hooks::{after_operation, before_operation};
use http::StatusCode;

use super::{
    Collection,
    query::{Output, Versioned},
    reject_uploads,
};
use crate::{db_context, locale_of};

pub(super) fn is_missing(id: &Id) -> bool {
    matches!(id, Id::Text(id) if id.is_empty()) || *id == Id::Number(0)
}

pub(super) async fn find_version_by_id(
    req: Req,
    collection: Collection,
    args: FindVersionById,
) -> Result<Option<Document>> {
    const OPERATION: HookOperation = HookOperation::FindVersionById;
    if is_missing(&args.id) {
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
    reject_uploads(&collection)?;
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

    let mut found = None;
    let mut id = Some(args.id);
    let is_inherited = !override_access && collection.access.read_versions.is_none();
    if is_inherited {
        let filter = versioned.without_trash(by_id.clone(), args.trash);
        let (with_parent, omits_parent) = select_parent(select.clone());
        found = find(filter, with_parent).await?;
        id = match &mut found {
            Some(version) => {
                let parent = version.get("parent").and_then(Id::from_value);
                if omits_parent {
                    version.shift_remove("parent");
                }
                parent
            }
            None => None,
        };
    }
    let access = versioned.access(id, args.disable_errors).await?;
    if access.is_denied() {
        return Ok(None);
    }
    let is_filtered = matches!(access, Access::Where(_));
    let filter = versioned.restrict(by_id, access);
    let filter = versioned.without_trash(filter, args.trash);
    if !is_inherited || is_filtered {
        found = find(filter.clone(), select.clone()).await?;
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

fn select_parent(select: Option<Select>) -> (Option<Select>, bool) {
    let Some(mut select) = select else {
        return (None, false);
    };
    let parent = select.0.get("parent");
    let omits_parent = match select.mode() {
        SelectMode::Include => parent != Some(&Value::Bool(true)),
        SelectMode::Exclude => parent == Some(&Value::Bool(false)),
    };
    match select.mode() {
        SelectMode::Include => select.0.insert("parent".into(), true.into()),
        SelectMode::Exclude => select.0.shift_remove("parent"),
    };
    (Some(select), omits_parent)
}
