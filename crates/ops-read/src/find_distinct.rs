use std::{collections::HashMap, sync::Arc};

use cargohold_contracts::{
    Access, AccessArgs, BoxFuture, DistinctPage, Document, EntityConfig, Error, FieldAccessArgs,
    FieldKind, FindDistinct, FlattenedField, HookOperation, Id, Load, OperationArgs, PageInfo,
    Relation, Req, Result, SanitizedCollection, Value, Virtual, db, execute_access, field,
};
use cargohold_hooks::{after_operation, before_operation, join_all};
use cargohold_query::{
    PathStart, Paths, QueryCheck, field_by_path, prefix_paths, resolve_virtual_fields,
};
use http::StatusCode;

use crate::{ReadScope, db_context, locale_of};

fn nothing(limit: Option<i64>) -> DistinctPage {
    DistinctPage {
        info: PageInfo {
            total_pages: 0,
            ..PageInfo::unpaged(0, limit.unwrap_or(0), 1)
        },
        values: Vec::new(),
    }
}

pub(crate) async fn find_distinct(req: Req, args: FindDistinct) -> Result<DistinctPage> {
    const OPERATION: HookOperation = HookOperation::FindDistinct;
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

    let access = scope.access(None, args.disable_errors).await?;
    if access.is_denied() {
        return Ok(nothing(args.limit));
    }
    let mut check = QueryCheck::new(&req, override_access)
        .with_access(&collection, access.clone())
        .show_hidden_fields(args.show_hidden_fields);
    let filter = scope.with_virtual_fields(args.filter.clone());
    let filter = QueryCheck::new(&req, override_access)
        .with_access(&collection, access.clone())
        .filter(&collection, filter)
        .await?;
    let mut filter = scope.restrict(filter, access);

    let config = &req.cms.config;
    let fields = &collection.flattened_fields;
    let Some(found) = field_by_path(config, fields, &args.field, true) else {
        return Err(Error::api(
            format!(
                "Field {} was not found in the collection {}",
                args.field, collection.slug
            ),
            StatusCode::BAD_REQUEST,
        ));
    };
    let distinct = found.field;
    if (distinct.hidden && !args.show_hidden_fields)
        || !can_read(&req, &collection, distinct).await?
    {
        return Err(Error::forbidden(&req.i18n));
    }

    let mut related_access = db::RelatedAccess::new();
    if !override_access {
        for (path, slug, access) in related_rules(&req, &collection, &args.field).await? {
            if access.is_denied() {
                return if args.disable_errors {
                    Ok(nothing(args.limit))
                } else {
                    Err(Error::query([args.field]))
                };
            }
            if let Some(access) = access.filter() {
                let related = req.cms.collection(slug)?;
                let access = resolve_virtual_fields(config, &related.flattened_fields, access);
                filter = filter.and(prefix_paths(access.clone(), &path));
                related_access.insert(path, access);
            }
        }
        check
            .filter(&collection, field(&args.field).exists(true))
            .await?;
        check.sort(&collection, args.sort.as_ref()).await?;
    }

    match &distinct.virtual_field {
        Some(Virtual::Path(path)) => {
            let path = match args.field.rsplit_once('.') {
                Some((parent, _)) => format!("{parent}.{path}"),
                None => path.clone(),
            };
            return distinct_of_relation(&req, args, path).await;
        }
        Some(Virtual::Unstored(true)) => {
            return Err(Error::internal(
                "Cannot findDistinct by a virtual field that isn't linked to a relationship field.",
            ));
        }
        _ => {}
    }

    let query = db::FindDistinct {
        limit: args.limit,
        locale: locale_of(&req),
        page: args.page,
        related_access: Some(related_access),
        sort: args.sort.clone(),
        filter,
        ..db::FindDistinct::new(collection.slug.as_str(), args.field.as_str())
    };
    let mut page = req.cms.db.find_distinct(&db_context(&req), query).await?;
    if distinct.relation_to().is_some() {
        page.values =
            join_all(page.values.into_iter().map(|value| -> BoxFuture<'_, _> {
                Box::pin(populate(&req, distinct, &args, value))
            }))
            .await?;
    }
    after_operation(
        &req,
        &collection,
        OPERATION,
        override_access,
        &operation_args,
        page,
    )
    .await
}

async fn distinct_of_relation(req: &Req, args: FindDistinct, path: String) -> Result<DistinctPage> {
    let name = args.field.clone();
    let args = FindDistinct {
        field: path.clone(),
        ..args
    };
    let mut page = req
        .cms
        .operations
        .read
        .find_distinct(req.clone(), args)
        .await?;
    for value in &mut page.values {
        if let Some(found) = value.shift_remove(&path) {
            value.insert(name.clone(), found);
        }
    }
    Ok(page)
}

async fn can_read(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    field: &FlattenedField,
) -> Result<bool> {
    let Some(access) = &field.access.read else {
        return Ok(true);
    };
    let args = FieldAccessArgs {
        req: req.clone(),
        entity: EntityConfig::Collection(collection.clone()),
        id: None,
        data: None,
        doc: None,
        sibling_data: None,
        block_data: None,
    };
    access.call(args).await
}

async fn related_rules<'a>(
    req: &'a Req,
    collection: &'a Arc<SanitizedCollection>,
    path: &str,
) -> Result<Vec<(String, &'a str, Access)>> {
    let start = PathStart::new(collection).show_hidden_fields(true);
    let mut paths = Paths::of(req).resolve(start, path)?;
    if let [.., relation, last] = paths.as_slice()
        && last.path == "id"
        && matches!(
            relation
                .field
                .as_deref()
                .and_then(|field| field.relation_to()),
            Some(Relation::One(_))
        )
    {
        paths.pop();
    }
    let mut known: HashMap<&str, Access> = HashMap::new();
    let mut rules = Vec::new();
    let mut relation = String::new();
    for hop in paths.windows(2) {
        if !relation.is_empty() {
            relation.push('.');
        }
        relation.push_str(&hop[0].path);
        let Some(related) = hop[1].collection else {
            continue;
        };
        let access = match known.get(related.slug.as_str()) {
            Some(access) => access.clone(),
            None => {
                let args = AccessArgs::new(req, &related.slug);
                execute_access(related.access.read.as_ref(), args, true).await?
            }
        };
        known.insert(&related.slug, access.clone());
        rules.push((relation.clone(), related.slug.as_str(), access));
    }
    Ok(rules)
}

async fn populate(
    req: &Req,
    field: &FlattenedField,
    args: &FindDistinct,
    mut row: Document,
) -> Result<Document> {
    let depth = args.depth.unwrap_or(0);
    let max_depth = match &field.kind {
        FieldKind::Relationship(field) => field.max_depth,
        FieldKind::Upload(field) => field.max_depth,
        _ => None,
    };
    let depth = max_depth.map_or(depth, |max| max.min(depth));
    let Some(value) = field.name().and_then(|name| row.get_mut(name)) else {
        return Ok(row);
    };
    let (slug, value) = match field.relation_to() {
        Some(Relation::One(slug)) => (slug.clone(), value),
        _ => {
            let slug = value.get("relationTo").and_then(Value::as_str);
            let (Some(slug), Some(_)) = (slug, value.get("value")) else {
                return Ok(row);
            };
            (slug.to_string(), &mut value["value"])
        }
    };
    let Some(related) = req.cms.config.collection(&slug) else {
        return Ok(row);
    };
    let Some(id) = Id::from_value(value).filter(|_| depth > 0) else {
        return Ok(row);
    };
    let populate = args.populate.as_ref();
    let load = Load {
        current_depth: Some(1),
        depth: Some(depth),
        override_access: args.override_access,
        populate: args.populate.clone(),
        select: populate
            .and_then(|populate| populate.get(&slug).cloned())
            .or_else(|| related.default_populate.clone()),
        ..Load::new(slug, id)
    };
    if let Some(doc) = req.data_loader.load(req, load).await? {
        let is_trashed = related.trash && doc.get("deletedAt").is_some_and(|time| !time.is_null());
        *value = if is_trashed { Value::Null } else { doc.into() };
    }
    Ok(row)
}
