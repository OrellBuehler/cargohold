use cargohold_contracts::{
    AfterChangeArgs, BeforeChangeArgs, Document, DocumentExt, Error, Find, Operation, Result,
    UpdateById, Value, field,
};
use cargohold_local_api::LocalApi;
use http::StatusCode;

use super::{
    NestedDocsOptions,
    breadcrumbs::{can_override_access, populate_breadcrumbs, refresh_request},
    has_drafts, has_status,
};

pub(super) async fn populate(
    options: &NestedDocsOptions,
    args: BeforeChangeArgs,
) -> Result<Document> {
    populate_breadcrumbs(
        options,
        &args.collection,
        args.data,
        args.original_doc.as_deref(),
        options.override_access || args.override_access,
        &args.req,
    )
    .await
}

pub(super) async fn resave_children(
    options: &NestedDocsOptions,
    args: AfterChangeArgs,
) -> Result<()> {
    let AfterChangeArgs {
        collection,
        doc,
        req,
        ..
    } = args;
    if has_drafts(&collection) && !has_status(&doc, "published") {
        return Ok(());
    }
    let override_access = options.override_access || args.override_access;
    let override_access = can_override_access(override_access, &req);
    let id = doc.get("id").cloned().unwrap_or_default();
    let find = |draft| {
        let children = Find::new(collection.slug.as_str())
            .depth(0)
            .disable_errors(true)
            .draft(draft)
            .limit(0)
            .override_access(override_access)
            .filter(field(options.parent_field()).equals(id.clone()))
            .req(&req);
        req.cms.find(children)
    };
    let mut children = find(true).await?.docs;
    children.retain(|child| has_status(child, "draft"));
    children.extend(find(false).await?.docs);
    children.sort_by_cached_key(|child| {
        let updated_at = child.text("updatedAt").map(str::to_owned);
        (child.id(), updated_at, has_status(child, "published"))
    });

    let refresh = refresh_request(override_access, &req);
    let resave = async |child: Document| {
        let id = child.id().unwrap_or_default();
        let is_draft = !has_status(&child, "published");
        let data =
            populate_breadcrumbs(options, &collection, child, None, override_access, &req).await?;
        let update = UpdateById::new(collection.slug.as_str(), id, data)
            .depth(0)
            .draft(is_draft)
            .override_access(true)
            .req(&refresh);
        req.cms.update_by_id(update).await
    };
    for child in children {
        let Err(error) = resave(child).await else {
            continue;
        };
        tracing::error!(
            "Nested Docs plugin encountered an error while re-saving a child document."
        );
        tracing::error!("{error}");
        let errors = error.data.as_ref().and_then(|data| data.get("errors"));
        let has_errors = errors
            .and_then(Value::as_array)
            .is_some_and(|errors| !errors.is_empty());
        if error.is("ValidationError") && has_errors {
            return Err(Error::api(
                "Could not publish or save changes: One or more children are invalid.",
                StatusCode::BAD_REQUEST,
            ));
        }
        break;
    }
    Ok(())
}

pub(super) async fn resave_self(options: &NestedDocsOptions, args: AfterChangeArgs) -> Result<()> {
    let AfterChangeArgs { doc, req, .. } = args;
    let (Operation::Create, Some(id)) = (args.operation, doc.id()) else {
        return Ok(());
    };
    let name = options.breadcrumbs_field();
    let mut breadcrumbs = doc.get(name).cloned().unwrap_or_default();
    match &mut breadcrumbs {
        Value::Array(rows) => {
            if let Some(Value::Object(row)) = rows.last_mut() {
                row.insert("doc".into(), id.clone().into());
            }
        }
        Value::Null => breadcrumbs = Value::Array(Vec::new()),
        _ => return Ok(()),
    }
    let data = Document::from_iter([(name.to_owned(), breadcrumbs)]);
    let is_draft = has_drafts(&args.collection) && !has_status(&doc, "published");
    let override_access = options.override_access || args.override_access;
    let update = UpdateById::new(args.collection.slug.as_str(), id, data)
        .depth(0)
        .draft(is_draft)
        .override_access(true)
        .req(&refresh_request(override_access, &req));
    if let Err(error) = req.cms.update_by_id(update).await {
        tracing::error!(
            "Nested Docs plugin has had an error while adding breadcrumbs during document creation."
        );
        tracing::error!("{error}");
    }
    Ok(())
}
