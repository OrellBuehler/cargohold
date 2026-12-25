use cargohold_contracts::{
    BaseFilterArgs, Document, Id, Node, Req, Result, SanitizedCollection, Value, json,
};
use cargohold_versions::hierarchy::{LoadTree, ancestors, load_tree};
use tracing::warn;

use crate::{
    component::{self, Props, ui},
    list::plural,
    preferences,
    route::parse_id,
};

const LIMIT: i64 = 100;

pub(crate) async fn render(req: &Req, slug: &str, params: &Document) -> Node {
    let collection = req.cms.config.collection(slug);
    let Some((collection, _)) = collection.zip(req.user.as_ref()) else {
        return Node::default();
    };
    let mut tab = ui("HierarchySidebarTab");
    tab.props = props(req, collection, params)
        .await
        .unwrap_or_else(|error| {
            warn!("Failed to fetch hierarchy data for {slug}: {error}");
            Props::new()
        });
    tab.props
        .insert("hierarchyCollectionSlug".into(), slug.into());
    tab.into()
}

async fn props(req: &Req, collection: &SanitizedCollection, params: &Document) -> Result<Props> {
    let slug = collection.slug.as_str();
    let Some(settings) = collection.hierarchy.get() else {
        return Ok(Props::new());
    };
    let parent_name = settings.parent_field_name.as_deref().unwrap_or("parent");
    let specific = settings.collection_specific.get();

    let key = format!("{}-{slug}", preferences::HIERARCHY_TREE);
    let stored = preferences::get(req, &key).await?.unwrap_or_default();
    let list = |name: &str| stored.get(name).and_then(Value::as_array);
    let expanded = list("expandedNodes").into_iter().flatten();
    let mut expanded: Vec<_> = expanded.filter_map(Id::from_value).collect();
    let types = list("selectedFilters").into_iter().flatten();
    let types: Vec<_> = types
        .filter_map(|slug| Some(slug.as_str()?.to_owned()))
        .collect();

    let selected = params.get(parent_name).and_then(Value::as_str);
    let selected = selected.filter(|id| !id.is_empty());
    let selected_id = selected.map(|id| parse_id(req, Some(collection), id));
    let mut selected_parent = None;
    if let Some(id) = &selected_id {
        let mut chain = ancestors(req, slug, id.clone()).await?;
        chain.pop();
        selected_parent = chain.last().map(|parent| parent.id.clone());
        let chain = chain.into_iter().rev().map(|ancestor| ancestor.id);
        for id in chain.chain([id.clone()]) {
            if !expanded.contains(&id) {
                expanded.push(id);
            }
        }
    }

    let admin = &collection.admin;
    let base = admin.base_filter.as_ref();
    let base_filter = match base.or(admin.base_list_filter.as_ref()) {
        Some(base) => {
            let args = BaseFilterArgs {
                req: req.clone(),
                limit: LIMIT,
                page: 1,
                sort: Some("id".into()),
            };
            base.call(args).await?
        }
        None => None,
    };
    let tree = LoadTree {
        collection: slug.into(),
        expanded: expanded.clone(),
        filter: base_filter.clone(),
        limit: settings.admin.tree_limit,
        selected: selected_id,
        selected_parent,
        types: types.clone(),
    };
    let tree = load_tree(req, tree).await?;

    let mut options = Vec::new();
    for slug in settings
        .related_collections
        .keys()
        .filter(|_| specific.is_some())
    {
        let label = req.cms.config.collection(slug);
        let label = label.and_then(|other| plural(req, other).as_str().map(str::to_owned));
        options.push((label.unwrap_or_else(|| slug.clone()), slug));
    }
    options.sort_by_cached_key(|(label, _)| label.to_lowercase());
    let options = options
        .into_iter()
        .map(|(label, slug)| json!({ "label": label, "value": slug }));

    Ok(component::props([
        ("baseFilter", json!(base_filter).into()),
        (
            "collectionSpecificOptions",
            options.collect::<Value>().into(),
        ),
        ("initialData", json!(tree).into()),
        ("initialExpandedNodes", json!(expanded).into()),
        ("initialSelectedFilters", json!(types).into()),
        ("parentFieldName", parent_name.into()),
        ("selectedNodeId", json!(selected).into()),
        ("treeLimit", json!(settings.admin.tree_limit).into()),
        (
            "typeFieldName",
            json!(specific.and_then(|specific| specific.field_name.as_ref())).into(),
        ),
        ("useAsTitle", json!(admin.use_as_title).into()),
    ]))
}
