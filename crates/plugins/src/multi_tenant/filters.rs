use std::sync::Arc;

use cargohold_contracts::{
    Access, BaseFilterArgs, BlockRef, Collection, Error, Field, FieldKind, FilterOptions,
    FilterOptionsArgs, Function, Id, Req, Result, Value, Where, field, json,
};
use cargohold_js::Js;

use super::{
    Setup,
    tenants::{Tenancy, get_tenant_from_cookie, get_user_tenant_ids},
};

pub fn get_tenant_list_filter(
    req: &Req,
    filter_field_name: &str,
    doc_tenant_id: Option<&Value>,
    tenancy: &Tenancy,
) -> Option<Where> {
    let is_in = |ids: Value| Some(field(filter_field_name).is_in(ids));
    let selected = match doc_tenant_id.filter(|id| !id.is_null()) {
        Some(id) => Some(id.clone()),
        None => get_tenant_from_cookie(&req.headers, tenancy.id_type(req)).map(Into::into),
    };
    match selected.filter(Js::is_truthy) {
        Some(ids @ Value::Array(_)) => return is_in(ids),
        Some(id) => return is_in(json!([id])),
        None => {}
    }
    if tenancy.has_access_to_all(req.user.as_ref()) {
        return None;
    }
    let own: Vec<Id> = get_user_tenant_ids(req.user.as_ref(), tenancy);
    if own.is_empty() {
        None
    } else {
        is_in(json!(own))
    }
}

pub(super) fn add_base_filter(
    collection: &mut Collection,
    setup: &Arc<Setup>,
    filter_field_name: String,
) {
    let admin = &mut collection.admin;
    let original = admin.base_filter.take().or(admin.base_list_filter.clone());
    let setup = setup.clone();
    admin.base_filter = Some(Function::new(move |args: BaseFilterArgs| {
        let original = original.clone();
        let own = get_tenant_list_filter(&args.req, &filter_field_name, None, &setup.tenancy);
        async move {
            let original = match original {
                Some(original) => original.call(args).await?,
                None => None,
            };
            let filters: Vec<_> = original.into_iter().chain(own).collect();
            Ok::<_, Error>((!filters.is_empty()).then(|| Where::all_of(filters)))
        }
    }));
}

pub(super) fn filter_relationships(
    fields: &mut [Field],
    setup: &Arc<Setup>,
    block_references: &mut Vec<String>,
) -> Result<()> {
    for field in fields {
        if let Some(fields) = field.fields_mut() {
            filter_relationships(fields, setup, block_references)?;
            continue;
        }
        match &mut field.kind {
            FieldKind::Relationship(kind) => {
                let related = kind.relation_to.collections();
                if let Some(slug) = related.iter().find(|slug| setup.globals.contains(slug)) {
                    let message = format!(
                        "The collection {slug} is a global collection and cannot be related to a tenant enabled collection."
                    );
                    return Err(Error::configuration("Error", message));
                }
                if related.iter().any(|slug| setup.collections.contains(slug)) {
                    let original = kind.filter_options.take();
                    kind.filter_options = Some(tenant_filter(original, setup.clone()));
                }
            }
            FieldKind::Blocks(kind) => {
                for block in &mut kind.blocks {
                    match block {
                        BlockRef::Block(block) => {
                            filter_relationships(&mut block.fields, setup, block_references)?;
                        }
                        BlockRef::Slug(slug) => {
                            if !block_references.contains(slug) {
                                block_references.push(slug.clone());
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn tenant_filter(original: Option<FilterOptions>, setup: Arc<Setup>) -> FilterOptions {
    FilterOptions::function(move |args: FilterOptionsArgs| {
        let original = original.clone();
        let setup = setup.clone();
        async move {
            let access = match original {
                Some(FilterOptions::Function(function)) => function.call(args.clone()).await?,
                Some(FilterOptions::Where(filter)) => Access::Where(filter),
                None => Access::Allow,
            };
            let related = args.relation_to.as_ref();
            let is_shared = related.is_some_and(|slug| !setup.collections.contains(slug));
            if is_shared || access.is_denied() {
                return Ok(access);
            }
            let own = get_tenant_list_filter(
                &args.req,
                &setup.tenant_field,
                args.data.get(&setup.tenant_field),
                &setup.tenancy,
            );
            Ok::<_, Error>(match (access, own) {
                (access, None) => access,
                (Access::Where(filter), Some(own)) => Access::Where(Where::all_of([filter, own])),
                (_, Some(own)) => Access::Where(own),
            })
        }
    })
}
