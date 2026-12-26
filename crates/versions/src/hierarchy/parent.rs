use std::collections::HashSet;

use cargohold_contracts::{
    BeforeChangeArgs, Entity, Error, FieldError, FindById, Function, Hook, Id, IdType, Operation,
    Req, Result, Select, Value, db, field,
};
use http::StatusCode;

use super::{Names, id_of};
use crate::{db_context, latest::has_drafts};

pub fn check_parent() -> Hook<BeforeChangeArgs> {
    Function::new(|mut args: BeforeChangeArgs| async move {
        let changed = read_number(&args).map(|(parent, id)| {
            args.data.insert(parent, id.into());
            args.data.clone()
        });
        check(&args).await?;
        Ok::<_, Error>(changed)
    })
}

fn read_number(args: &BeforeChangeArgs) -> Option<(String, i64)> {
    let parent = Names::of(&args.collection)?.parent;
    let id_type = args
        .collection
        .custom_id_type
        .unwrap_or_else(|| args.req.cms.db.default_id_type());
    let id = args
        .data
        .get(parent)
        .filter(|_| id_type == IdType::Number)
        .and_then(Value::as_str)?;
    Some((parent.into(), id.trim().parse().ok()?))
}

async fn check(args: &BeforeChangeArgs) -> Result<()> {
    let collection = &args.collection;
    let Some(names) = Names::of(collection) else {
        return Ok(());
    };
    let original = args.original_doc.as_ref();
    let stored = original.and_then(|doc| doc.get(names.parent));
    let submitted = args.data.get(names.parent);
    let id = original
        .and_then(|doc| id_of(doc.get("id")))
        .or_else(|| id_of(args.data.get("id")));
    let parent = submitted.or(stored);
    let Some(parent) = id_of(parent) else {
        return match parent {
            Some(value) if !value.is_null() && id.is_none() => {
                Err(invalid_parent(&args.req, &collection.slug, names.parent))
            }
            _ => Ok(()),
        };
    };

    let status = args.data.get("_status").and_then(|status| status.as_str());
    let has_drafts = has_drafts(collection);
    let is_moved = submitted.is_some() && submitted != stored;
    let is_published = has_drafts && status == Some("published");
    if !is_moved && !is_published {
        let hides_change =
            !args.draft && args.operation == Operation::Update && has_drafts && submitted.is_some();
        let Some(id) = id.clone().filter(|_| hides_change) else {
            return Ok(());
        };
        let query = db::FindOne {
            select: Some(Select::include([names.parent])),
            filter: field("id").equals(id),
            ..db::FindOne::new(collection.slug.as_str())
        };
        let db = &args.req.cms.db;
        let doc = db.find_one(&db_context(&args.req), query).await?;
        if doc.is_some_and(|doc| id_of(doc.get(names.parent)).as_ref() == Some(&parent)) {
            return Ok(());
        }
    }

    let is_draft = match args.operation {
        Operation::Validate => status == Some("draft"),
        _ => args.draft,
    };
    for draft in [false, true] {
        let is_checked = if draft {
            has_drafts
        } else {
            !is_draft || !has_drafts
        };
        if is_checked && leads_back(args, &names, &parent, id.as_ref(), draft).await? {
            return Err(invalid_parent(&args.req, &collection.slug, names.parent));
        }
    }
    let has_next_number =
        collection.custom_id_type.is_none() && args.req.cms.db.default_id_type() == IdType::Number;
    let names_number = matches!(parent, Id::Number(_));
    if args.operation == Operation::Create && has_next_number && names_number {
        let query = db::FindOne {
            select: Some(Select::include([names.parent])),
            filter: field("id").equals(parent.clone()),
            ..db::FindOne::new(collection.slug.as_str())
        };
        let db = &args.req.cms.db;
        let doc = db.find_one(&db_context(&args.req), query).await?;
        if doc.is_none() {
            let message = format!("Hierarchy item with ID {parent} not found");
            return Err(refused(&args.req, &collection.slug, names.parent, message));
        }
    }
    Ok(())
}

async fn leads_back(
    args: &BeforeChangeArgs,
    names: &Names<'_>,
    parent: &Id,
    id: Option<&Id>,
    draft: bool,
) -> Result<bool> {
    let mut seen = HashSet::new();
    let mut next = Some(parent.clone());
    while let Some(ancestor) = next {
        if Some(&ancestor) == id || !seen.insert(ancestor.to_string()) {
            return Ok(true);
        }
        let mut find = FindById::new(args.collection.slug.as_str(), ancestor)
            .depth(0)
            .draft(draft)
            .override_access(true)
            .show_hidden_fields(true);
        find.select = Some(Select::include([names.parent]));
        let read = &args.req.cms.operations.read;
        next = match read.find_by_id(args.req.clone(), find).await {
            Ok(doc) => doc.and_then(|doc| id_of(doc.get(names.parent))),
            Err(error) if error.status == StatusCode::NOT_FOUND => None,
            Err(error) => return Err(error),
        };
    }
    Ok(false)
}

fn invalid_parent(req: &Req, collection: &str, path: &str) -> Error {
    refused(req, collection, path, req.t("hierarchy:invalidParent"))
}

fn refused(req: &Req, collection: &str, path: &str, message: String) -> Error {
    let problem = FieldError {
        label: None,
        locale: None,
        message: message.clone(),
        path: path.into(),
        table_name: None,
    };
    let entity = Entity::Collection(collection);
    let mut error = Error::validation(&req.i18n, Some(entity), None, vec![problem]);
    error.message = message;
    error
}
