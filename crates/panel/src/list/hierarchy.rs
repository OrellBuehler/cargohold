use std::sync::Arc;

use cargohold_contracts::{
    Document, DocumentPermission, Error, Find, FindById, Hierarchy, Id, Joins, Node, Page, Req,
    Result, SanitizedCollection, Select, Value, Where, field, json,
};
use cargohold_fields::js::{is_truthy, to_text};
use tracing::warn;

use super::combine;
use crate::{
    client_config::static_label, component, context::Context, document::permissions::is_permitted,
    join::both,
};

const CONTENTS: &str = "_h_contents";
const LIMIT: i64 = 25;

pub(super) struct Args<'a> {
    pub(super) context: &'a Context,
    pub(super) collection: &'a Arc<SanitizedCollection>,
    pub(super) settings: &'a Hierarchy,
    pub(super) base_filter: Option<&'a Where>,
    pub(super) parent_id: Option<Id>,
    pub(super) search: Option<&'a str>,
    pub(super) type_filter: Option<&'a str>,
}

pub(super) struct Found {
    pub(super) children: Value,
    pub(super) data: Node,
    pub(super) provider: Node,
}

fn no_contents() -> Joins {
    Joins::Paths(std::iter::once((CONTENTS.to_owned(), None)).collect())
}

fn title(doc: &Document, name: &str, id: &Id) -> String {
    let title = match doc.get(name) {
        Some(Value::Object(locales)) => locales.values().next(),
        title => title,
    };
    title
        .filter(|title| is_truthy(Some(title)))
        .map_or_else(|| id.to_string(), to_text)
}

pub(super) async fn current(
    req: &Req,
    collection: &Arc<SanitizedCollection>,
    id: &Id,
) -> Option<Value> {
    let slug = collection.slug.as_str();
    let find = FindById::new(slug, id.clone())
        .depth(0)
        .disable_errors(true);
    let found = async {
        let Some(doc) = req
            .cms
            .operations
            .read
            .find_by_id(req.clone(), find)
            .await?
        else {
            return Result::<_, Error>::Ok(None);
        };
        let title_name = collection.admin.use_as_title.as_deref().unwrap_or("id");
        let title = title(&doc, title_name, id);
        let own_id = doc.get("id").cloned();
        let args = DocumentPermission::new(slug).id(id.clone()).data(doc);
        let auth = &req.cms.operations.auth;
        let allowed = auth.document_permissions(req.clone(), args).await?;
        Ok(Some(json!({
            "id": own_id,
            "hasUpdatePermission": is_permitted(&allowed.update),
            "title": title,
        })))
    };
    found.await.unwrap_or_else(|error| {
        warn!("Could not resolve hierarchy item: {id}: {error}");
        None
    })
}

async fn ancestors(
    req: &Req,
    collection: &SanitizedCollection,
    parent_name: &str,
    id: &Id,
) -> Vec<Value> {
    let title_name = collection.admin.use_as_title.as_deref().unwrap_or("id");
    let mut ancestors: Vec<Value> = Vec::new();
    let mut next = Some(id.clone());
    while let Some(id) = next.take() {
        let find = FindById::new(collection.slug.as_str(), id.clone())
            .depth(0)
            .joins(no_contents())
            .select(Select::include([parent_name, title_name]));
        let found = req.cms.operations.read.find_by_id(req.clone(), find).await;
        let Ok(Some(doc)) = found else {
            break;
        };
        ancestors.push(json!({ "id": id, "title": title(&doc, title_name, &id) }));
        let parent = doc.get(parent_name);
        next = parent
            .map(|parent| parent.get("id").unwrap_or(parent))
            .and_then(Id::from_value);
        let is_known = next
            .as_ref()
            .is_some_and(|next| ancestors.iter().any(|known| known["id"] == json!(next)));
        if is_known {
            break;
        }
    }
    ancestors.reverse();
    ancestors
}

fn plural(req: &Req, collection: &SanitizedCollection) -> Value {
    let label = collection.labels.as_ref().map(|labels| &labels.plural);
    label.map_or(Value::Null, |label| static_label(label, &req.i18n))
}

async fn page(req: &Req, slug: &str, filter: Where) -> Result<Page> {
    let find = Find::new(slug)
        .depth(0)
        .draft(true)
        .include_lock_status(true)
        .joins(no_contents())
        .limit(LIMIT)
        .page(1)
        .filter(filter);
    req.cms.operations.read.find(req.clone(), find).await
}

pub(super) async fn find(args: Args<'_>) -> Result<Found> {
    let Args {
        context,
        collection,
        settings,
        base_filter,
        parent_id,
        search,
        type_filter,
    } = args;
    let req = &context.req;
    let slug = collection.slug.as_str();
    let config = &req.cms.config;
    let parent_name = settings.parent_field_name.as_deref().unwrap_or("parent");
    let specific = settings.collection_specific.get();
    let type_name = specific.and_then(|specific| specific.field_name.as_deref());

    let (parent, breadcrumbs) = match &parent_id {
        Some(id) => {
            let find = FindById::new(slug, id.clone())
                .depth(0)
                .joins(no_contents());
            let parent = req.cms.operations.read.find_by_id(req.clone(), find);
            let (parent, ancestors) =
                both(parent, ancestors(req, collection, parent_name, id)).await;
            match parent {
                Ok(parent) => (parent, ancestors),
                Err(_) => {
                    warn!("Hierarchy item not found: {id}");
                    (None, Vec::new())
                }
            }
        }
        None => (None, Vec::new()),
    };

    let is_child = match &parent_id {
        None => Where::any_of([
            field(parent_name).exists(false),
            field(parent_name).equals(Value::Null),
        ]),
        Some(id) => field(parent_name).equals(json!(id)),
    };
    let title_name = collection.admin.use_as_title.as_deref().unwrap_or("id");
    let searched = search.map(|search| field(title_name).like(search));
    let types: Vec<&str> = type_filter
        .into_iter()
        .flat_map(|types| types.split(','))
        .filter(|name| *name != slug)
        .collect();
    let typed = type_name
        .filter(|_| !types.is_empty())
        .map(|name| Where::any_of([field(name).is_in(json!(types)), field(name).exists(false)]));
    let filter = combine([Some(is_child), searched, typed, base_filter.cloned()]);
    let children = page(req, slug, filter).await?;

    let mut base_filters = Document::new();
    let mut related = Document::new();
    for (related_slug, relation) in &settings.related_collections {
        let can_read = context.permissions.collections.get(related_slug);
        let can_read = can_read.is_some_and(|own| is_permitted(&own.read));
        let Some(other) = config.collection(related_slug) else {
            continue;
        };
        if related_slug == slug || !can_read {
            continue;
        }
        let admin = &other.admin;
        let base = admin
            .base_filter
            .as_ref()
            .or(admin.base_list_filter.as_ref());
        let base = match base {
            Some(base) => {
                let args = cargohold_contracts::BaseFilterArgs {
                    req: req.clone(),
                    limit: LIMIT,
                    page: 1,
                    sort: None,
                };
                base.call(args).await?
            }
            None => None,
        };
        if let Some(base) = &base {
            base_filters.insert(related_slug.clone(), json!(base));
        }
        let name = relation.field_name.as_str();
        let is_inside = match &parent_id {
            None => {
                let mut empty = vec![field(name).exists(false), field(name).equals(Value::Null)];
                if relation.has_many {
                    empty.push(field(name).equals(json!([])));
                }
                Where::any_of(empty)
            }
            Some(id) => field(name).is_in(json!([id])),
        };
        let title_name = admin.use_as_title.as_deref().unwrap_or("id");
        let searched = search.map(|search| field(title_name).like(search));
        match page(
            req,
            related_slug,
            combine([Some(is_inside), searched, base]),
        )
        .await
        {
            Ok(result) if result.info.total_docs > 0 => {
                let found = json!({
                    "fieldName": name,
                    "hasMany": relation.has_many,
                    "label": plural(req, other),
                    "result": result,
                });
                related.insert(related_slug.clone(), found);
            }
            Ok(_) => {}
            Err(error) => warn!("Failed to query related collection {related_slug}: {error}"),
        }
    }

    let allowed = match (type_name, &parent) {
        (Some(name), Some(parent)) => {
            let types = parent.get(name).and_then(Value::as_array);
            let types = types.into_iter().flatten().filter_map(Value::as_str);
            let types = types.map(|slug| {
                let label = config.collection(slug).map(|other| plural(req, other));
                json!({ "slug": slug, "label": label.unwrap_or_else(|| slug.into()) })
            });
            Some(types.collect::<Value>())
        }
        _ => None,
    };
    let above = breadcrumbs.len().saturating_sub(1);
    let above: Value = breadcrumbs
        .iter()
        .take(above)
        .map(|breadcrumb| breadcrumb["id"].clone())
        .collect();
    let provider = component::props([
        ("allowedCollections", json!(allowed).into()),
        ("expandedNodes", above.into()),
        ("parentFieldName", parent_name.into()),
        ("treeLimit", json!(settings.admin.tree_limit).into()),
        ("typeFieldName", json!(type_name).into()),
    ]);
    let mut provider = provider;
    provider.insert("parent".into(), json!(parent).into());
    let children = json!(children);
    let mut data = component::props([
        ("allowedCollections", json!(allowed).into()),
        ("breadcrumbs", json!(breadcrumbs).into()),
        ("childrenData", children.clone().into()),
        ("parentFieldName", parent_name.into()),
        ("relatedDocumentsByCollection", related.into()),
    ]);
    data.insert("parent".into(), json!(parent).into());
    data.insert("parentId".into(), json!(parent_id).into());
    if !base_filters.is_empty() {
        data.insert("relatedBaseFilters".into(), base_filters.into());
    }
    Ok(Found {
        children,
        data: Node::object(data),
        provider: Node::object(provider),
    })
}
