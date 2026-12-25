use std::collections::HashSet;

use cargohold_contracts::{
    Document, Error, Find, FindById, Id, Join, Joins, Locale, Req, Result, Select, Where, field,
};
use indexmap::IndexMap;
use serde::Serialize;

use super::{Names, id_of, paths::Paths};

const CONTENTS: &str = "_h_contents";
const LIMIT: i64 = 100;

#[derive(Clone, Debug, Default)]
pub struct LoadTree {
    pub collection: String,
    pub expanded: Vec<Id>,
    pub filter: Option<Where>,
    pub limit: Option<i64>,
    pub selected: Option<Id>,
    pub selected_parent: Option<Id>,
    pub types: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tree {
    pub docs: Vec<Document>,
    pub loaded_parents: IndexMap<String, LoadedParent>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedParent {
    pub has_more: bool,
    pub loaded_count: usize,
    pub total_docs: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Ancestor {
    pub id: Id,
    pub title: String,
}

pub async fn load_tree(req: &Req, args: LoadTree) -> Result<Tree> {
    let collection = req.cms.collection(&args.collection)?;
    let (Some(names), Some(hierarchy)) = (Names::of(collection), collection.hierarchy.get()) else {
        return Err(not_a_hierarchy(&args.collection));
    };
    let mut shared: Vec<Where> = Vec::new();
    let types: Vec<_> = args
        .types
        .iter()
        .filter(|slug| **slug != args.collection)
        .cloned()
        .collect();
    if let Some(name) = names.types.filter(|_| !types.is_empty()) {
        let mut allows = vec![field(name).is_in(types), field(name).exists(false)];
        if !hierarchy.related_collections.is_empty() {
            let all: Vec<_> = hierarchy.related_collections.keys().cloned().collect();
            allows.push(field(name).not_in(all));
        }
        shared.push(Where::any_of(allows));
    }
    shared.extend(args.filter);

    let limit = args.limit.or(hierarchy.admin.tree_limit).unwrap_or(LIMIT);
    let selected = args.selected.map(|id| id.to_string());
    let selected_parent = args.selected_parent.map(|id| id.to_string());
    let mut parents = vec![None];
    let mut seen = HashSet::new();
    parents.extend(
        args.expanded
            .into_iter()
            .filter(|id| seen.insert(id.to_string()))
            .map(Some),
    );

    let mut tree = Tree::default();
    for parent in parents {
        let key = parent.as_ref().map(Id::to_string);
        let selected = selected.as_ref().filter(|_| key == selected_parent);
        let is_child = match parent {
            Some(id) => field(names.parent).equals(id),
            None => field(names.parent).exists(false),
        };
        let filter = Where::all_of(std::iter::once(is_child).chain(shared.iter().cloned()));
        let mut loaded = LoadedParent {
            has_more: true,
            loaded_count: 0,
            total_docs: 0,
        };
        let mut page = 1;
        while loaded.has_more {
            let find = Find::new(args.collection.as_str())
                .depth(0)
                .filter(filter.clone())
                .joins(without_contents())
                .limit(limit)
                .page(page)
                .sort(names.title);
            let found = req.cms.operations.read.find(req.clone(), find).await?;
            loaded.has_more = found.info.has_next_page;
            loaded.loaded_count += found.docs.len();
            loaded.total_docs = found.info.total_docs;
            let is_found = selected.is_none_or(|selected| {
                let mut ids = found.docs.iter().filter_map(|doc| id_of(doc.get("id")));
                ids.any(|id| id.to_string() == *selected)
            });
            tree.docs.extend(found.docs);
            if is_found {
                break;
            }
            page += 1;
        }
        tree.loaded_parents
            .insert(key.unwrap_or_else(|| "null".into()), loaded);
    }
    Ok(tree)
}

pub async fn ancestors(req: &Req, collection: &str, id: Id) -> Result<Vec<Ancestor>> {
    let slug = collection;
    let collection = req.cms.collection(slug)?;
    let names = Names::of(collection).ok_or_else(|| not_a_hierarchy(slug))?;
    let paths = Paths {
        req,
        collection,
        names: &names,
    };
    let locale = req.locale.as_ref().map_or("", Locale::as_str);
    let mut seen = HashSet::new();
    let mut ancestors = Vec::new();
    let mut next = Some(id);
    while let Some(id) = next.filter(|id| seen.insert(id.to_string())) {
        let mut find = FindById::new(slug, id.clone())
            .depth(0)
            .joins(without_contents());
        find.select = Some(Select::include([names.parent, names.title]));
        let read = &req.cms.operations.read;
        let Ok(Some(doc)) = read.find_by_id(req.clone(), find).await else {
            break;
        };
        next = id_of(doc.get(names.parent));
        let title = paths.title(&doc, locale);
        ancestors.push(Ancestor {
            title: title.unwrap_or_else(|| id.to_string()),
            id,
        });
    }
    ancestors.reverse();
    Ok(ancestors)
}

fn without_contents() -> Joins {
    Joins::Paths(IndexMap::from([(CONTENTS.to_owned(), None::<Join>)]))
}

fn not_a_hierarchy(slug: &str) -> Error {
    Error::internal(format!("Collection {slug} is not a hierarchy"))
}
