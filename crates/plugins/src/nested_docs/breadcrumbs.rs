use std::sync::Arc;

use cargohold_contracts::{
    Context, Document, Entity, Error, FieldError, Req, Result, SanitizedCollection, Value,
};
use cargohold_js::{Assign, Js};

use super::{
    BreadcrumbArgs, NestedDocsOptions, has_drafts, has_status,
    parents::{id_of, parent_chain},
};

const ENFORCE_READ_ACCESS: &str = "nestedDocsEnforceReadAccess";

pub(super) fn can_override_access(override_access: bool, req: &Req) -> bool {
    override_access && req.context.get(ENFORCE_READ_ACCESS) != Some(true.into())
}

pub(super) fn refresh_request(override_access: bool, req: &Req) -> Req {
    if can_override_access(override_access, req) {
        return req.clone();
    }
    req.with(|parts| {
        parts.context = Context::default();
        parts.context.extend(req.context.to_document());
        parts.context.set(ENFORCE_READ_ACCESS, true);
    })
}

pub(super) async fn populate_breadcrumbs(
    options: &NestedDocsOptions,
    collection: &Arc<SanitizedCollection>,
    mut data: Document,
    original_doc: Option<&Document>,
    override_access: bool,
    req: &Req,
) -> Result<Document> {
    let parent_field = options.parent_field();
    let mut current = original_doc.cloned().unwrap_or_default();
    current.extend(data.clone());
    let own_id = original_doc.and_then(|doc| doc.get("id"));
    current.assign("id", own_id.filter(|id| !id.is_null()).or(data.get("id")));

    let chain = parent_chain(
        req,
        &collection.slug,
        parent_field,
        &current,
        can_override_access(override_access, req),
    )
    .await?;

    if chain.is_circular_to_self && has_drafts(collection) && has_status(&data, "draft") {
        tracing::warn!(
            "Nested Docs plugin found that the parent of the draft with ID {} in the \"{}\" collection leads back to it. The loop must be resolved before it can be published.",
            current.get("id").to_text(),
            collection.slug
        );
    } else if chain.is_circular_to_self {
        let message = req.t("hierarchy:invalidParent");
        let error = FieldError {
            label: None,
            locale: None,
            message: message.clone(),
            path: parent_field.into(),
            table_name: None,
        };
        let entity = Entity::Collection(&collection.slug);
        let mut error = Error::validation(&req.i18n, Some(entity), None, vec![error]);
        error.message = message;
        return Err(error);
    }

    if current.get(parent_field).is_some_and(Value::is_object) {
        let id = id_of(current.get(parent_field)).map(Value::from);
        current.assign(parent_field, id);
    }
    let rows = match current.get(options.breadcrumbs_field()) {
        Some(Value::Array(rows)) => rows.clone(),
        _ => Vec::new(),
    };
    let mut docs = chain.parents;
    docs.push(current);

    let breadcrumbs = (0..docs.len()).map(|index| {
        let id = id_of(docs[index].get("id"));
        let mut own = rows.iter().rev().filter_map(Value::as_object);
        let row = own.find(|row| id_of(row.get("doc")) == id);
        let args = BreadcrumbArgs {
            docs: docs[..=index].to_vec(),
            doc: docs[index].clone(),
            collection: collection.clone(),
            req: req.clone(),
        };
        let label = match (&options.generate_label, &collection.admin.use_as_title) {
            (Some(generate), _) => generate.call(args.clone()),
            (None, Some(field)) => match args.doc.get(field) {
                Some(title @ (Value::String(_) | Value::Number(_))) => Some(title.to_text()),
                _ => Some(String::new()),
            },
            (None, None) => Some(String::new()),
        };
        let has_empty_columns = args.doc.contains_key("id") && req.cms.db.name() != "mongoose";
        let label = label
            .map(Value::from)
            .or(has_empty_columns.then_some(Value::Null));
        let url = options.generate_url.as_ref();
        let url = url.and_then(|generate| generate.call(args.clone()));
        row.cloned()
            .unwrap_or_default()
            .with("doc", args.doc.get("id"))
            .with("label", label)
            .with("url", url)
    });
    let breadcrumbs: Value = breadcrumbs.collect();
    data.insert(options.breadcrumbs_field().into(), breadcrumbs);
    Ok(data)
}
