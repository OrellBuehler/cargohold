use std::sync::Arc;

use cargohold_contracts::{
    Access, AccessArgs, FieldKind, Join, JoinField, Joins, Relation, Req, Result,
    SanitizedCollection, SanitizedJoin, Where, execute_access, field,
};
use indexmap::IndexMap;

use crate::{
    check::{QueryCheck, Scope},
    filter::{exclude_trashed, resolve_virtual_fields},
};

pub async fn joins_for(
    req: &Req,
    collection: &SanitizedCollection,
    joins: Option<Joins>,
    override_access: bool,
) -> Result<Joins> {
    let requested = match joins {
        Some(Joins::Disabled) => return Ok(Joins::Disabled),
        Some(Joins::Paths(paths)) => paths,
        None => IndexMap::new(),
    };
    let query_of = |join: &SanitizedJoin| match requested.get(&join.join_path) {
        Some(query) => query.clone(),
        None => Some(Join::default()),
    };
    let mut joins = IndexMap::new();
    for (slug, targets) in &collection.joins {
        for join in targets {
            let query = match query_of(join) {
                Some(query) => join_query(req, slug, join, query, override_access).await?,
                None => None,
            };
            joins.insert(join.join_path.clone(), query);
        }
    }
    for join in &collection.polymorphic_joins {
        let query = match query_of(join) {
            Some(query) => polymorphic_query(req, join, query, override_access).await?,
            None => None,
        };
        joins.insert(join.join_path.clone(), query);
    }
    Ok(Joins::Paths(joins))
}

fn join_field(join: &SanitizedJoin) -> Option<&JoinField> {
    match &join.field.kind {
        FieldKind::Join(field) => Some(field),
        _ => None,
    }
}

async fn polymorphic_query(
    req: &Req,
    join: &SanitizedJoin,
    query: Join,
    override_access: bool,
) -> Result<Option<Join>> {
    let targets = join_field(join).map_or(&[][..], |field| field.collection.collections());
    let mut readable = Vec::with_capacity(targets.len());
    for slug in targets {
        let target = join_query(req, slug, join, query.clone(), override_access).await?;
        if let Some(target) = target {
            let filter = target.filter.unwrap_or_default();
            readable.push(filter.and(field("relationTo").equals(slug.as_str())));
        }
    }
    Ok((!readable.is_empty()).then(|| Join {
        filter: Some(Where::any_of(readable)),
        ..query
    }))
}

async fn join_query(
    req: &Req,
    slug: &str,
    join: &SanitizedJoin,
    query: Join,
    override_access: bool,
) -> Result<Option<Join>> {
    let config = &req.cms.config;
    let collection: &Arc<SanitizedCollection> = req.cms.collection(slug)?;
    let mut access = Access::Allow;
    if !override_access {
        let args = AccessArgs::new(req, slug);
        access = execute_access(collection.access.read.as_ref(), args, true).await?;
        if access.is_denied() {
            return Ok(None);
        }
    }
    let field = join_field(join);
    let mut filter = query.filter.unwrap_or_default();
    if let Some(own) = field.and_then(|field| field.filter.clone()) {
        filter = filter.and(own);
    }
    let fields = &collection.flattened_fields;
    let scope = Scope {
        is_polymorphic_join: field
            .is_some_and(|field| matches!(field.collection, Relation::Many(_))),
        ..Scope::from(collection)
    };
    let mut check = QueryCheck::new(req, override_access).with_access(collection, access.clone());
    let mut filter = check
        .filter(scope, resolve_virtual_fields(config, fields, filter))
        .await?;
    let sort = query
        .sort
        .as_ref()
        .or_else(|| field?.default_sort.as_ref())
        .or(collection.default_sort.as_ref());
    check.sort(collection, sort).await?;
    if let Some(access) = access.filter() {
        filter = filter.and(resolve_virtual_fields(config, fields, access));
    }
    Ok(Some(Join {
        filter: Some(exclude_trashed(collection, false, filter)),
        ..query
    }))
}
