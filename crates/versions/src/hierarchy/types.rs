use std::slice;

use cargohold_contracts::{
    BeforeValidateArgs, Document, EntityConfig, Error, Field, Find, FindById, Function, Hook, Id,
    Result, Select, ValidateArgs, Validity, Value, Where, field,
};
use cargohold_fields::{js::to_text, validate_default};
use http::StatusCode;

use super::{Names, id_of};

pub fn check_types() -> Hook<BeforeValidateArgs> {
    Function::new(|args: BeforeValidateArgs| async move {
        check(&args).await?;
        Ok::<_, Error>(None::<Document>)
    })
}

fn texts(value: Option<&Value>) -> Vec<String> {
    let values = value.and_then(Value::as_array);
    values
        .into_iter()
        .flatten()
        .filter_map(|value| value.as_str().map(str::to_owned))
        .collect()
}

fn without(all: &[String], kept: &[String]) -> Vec<String> {
    let is_gone = |slug: &&String| !kept.contains(slug);
    all.iter().filter(is_gone).cloned().collect()
}

async fn check(args: &BeforeValidateArgs) -> Result<()> {
    let slug = args.collection.slug.as_str();
    let Some(names) = Names::of(&args.collection) else {
        return Ok(());
    };
    let Some(types_name) = names.types else {
        return Ok(());
    };
    let folder = Folder {
        args,
        slug,
        parent_name: names.parent,
        types_name,
        configured: args
            .collection
            .hierarchy
            .get()
            .map(|hierarchy| hierarchy.related_collections.keys().cloned().collect())
            .unwrap_or_default(),
    };
    folder.check_parent().await?;
    folder.check_contents().await
}

struct Folder<'a> {
    args: &'a BeforeValidateArgs,
    slug: &'a str,
    parent_name: &'a str,
    types_name: &'a str,
    configured: Vec<String>,
}

impl Folder<'_> {
    fn stored(&self, name: &str) -> Option<&Value> {
        self.args.original_doc.as_ref()?.get(name)
    }

    fn error(&self, problem: impl std::fmt::Display) -> Error {
        let is_name = |name: &&Value| name.as_str().is_some_and(|name| !name.is_empty());
        let name = self.args.data.get("name").filter(is_name);
        let name = name.or_else(|| self.stored("name")).and_then(Value::as_str);
        let name = name.unwrap_or("undefined");
        let message = format!("The folder \"{name}\" {problem}");
        Error::api(message, StatusCode::BAD_REQUEST)
    }

    async fn check_parent(&self) -> Result<()> {
        let data = &self.args.data;
        let submitted_parent = data.get(self.parent_name);
        let submitted_types = data.get(self.types_name);
        let stored_parent = self.stored(self.parent_name);
        let stored_types = self.stored(self.types_name);
        let parent = id_of(submitted_parent.or(stored_parent));
        let types = texts(submitted_types.or(stored_types));

        let is_changed = if self.args.original_doc.is_some() {
            let stored_types = texts(stored_types);
            parent != id_of(stored_parent)
                || types.len() != stored_types.len()
                || !without(&types, &stored_types).is_empty()
        } else {
            submitted_parent.is_some() || submitted_types.is_some()
        };
        let Some(parent) = parent.filter(|_| is_changed) else {
            return Ok(());
        };
        let req = &self.args.req;
        let mut find = FindById::new(self.slug, parent).override_access(true);
        find.select = Some(Select::include([self.types_name]));
        let parent = req
            .cms
            .operations
            .read
            .find_by_id(req.clone(), find)
            .await?;
        let allowed = texts(parent.as_ref().and_then(|doc| doc.get(self.types_name)));
        let allows_all =
            !self.configured.is_empty() && without(&self.configured, &allowed).is_empty();
        if allowed.is_empty() || allows_all {
            return Ok(());
        }
        if types.is_empty() {
            return Err(self.error(
                "must have folder-type set since its parent folder has a folder-type set.",
            ));
        }
        let refused = without(&types, &allowed);
        if refused.is_empty() {
            return Ok(());
        }
        Err(self.error(format_args!(
            "cannot allow collection types that its parent does not allow: {}",
            refused.join(", ")
        )))
    }

    async fn check_contents(&self) -> Result<()> {
        let types = texts(self.args.data.get(self.types_name));
        if types.is_empty() {
            return Ok(());
        }
        let mut stored = texts(self.stored(self.types_name));
        if stored.is_empty() {
            stored.clone_from(&self.configured);
        }
        let removed = without(&stored, &types);
        let id = id_of(self.stored("id"));
        let Some(id) = id.filter(|_| !removed.is_empty()) else {
            return Ok(());
        };

        let mut dependents = None;
        for collection in &removed {
            let filter = field(self.parent_name).equals(id.clone());
            if self.has_any(collection, filter).await? {
                dependents = Some("documents");
                break;
            }
        }
        if dependents.is_none() {
            let mut is_wider = vec![field(self.types_name).is_in(removed.clone())];
            if !without(&self.configured, &types).is_empty() {
                is_wider.push(field(self.types_name).exists(false));
                is_wider.push(field(self.types_name).not_in(self.configured.clone()));
            }
            let filter =
                Where::all_of([field(self.parent_name).equals(id), Where::any_of(is_wider)]);
            if self.has_any(self.slug, filter).await? {
                dependents = Some("folders");
            }
        }
        let Some(dependents) = dependents else {
            return Ok(());
        };
        let config = &self.args.req.cms.config;
        let labels: Vec<_> = removed
            .into_iter()
            .map(|slug| {
                let collection = config.collection(&slug);
                let labels = collection.and_then(|collection| collection.labels.as_ref());
                labels
                    .and_then(|labels| labels.plural.resolve(&self.args.req.i18n))
                    .map_or(slug, Into::into)
            })
            .collect();
        Err(self.error(format_args!(
            "contains {dependents} that still belong to the following collections: {}",
            labels.join(", ")
        )))
    }

    async fn has_any(&self, collection: &str, filter: Where) -> Result<bool> {
        let req = &self.args.req;
        let find = Find::new(collection)
            .depth(0)
            .filter(filter)
            .limit(1)
            .override_access(true)
            .pagination(false);
        let page = req.cms.operations.read.find(req.clone(), find).await?;
        Ok(!page.docs.is_empty())
    }
}

pub fn check_item(field: &mut Field, hierarchy: &str, types: &str) {
    let own = field.validate.take();
    let hierarchy = hierarchy.to_owned();
    let types = types.to_owned();
    field.validate = Some(Function::new(move |args: ValidateArgs| {
        let own = own.clone();
        let hierarchy = hierarchy.clone();
        let types = types.clone();
        async move {
            let validity = match own {
                Some(own) => own.call(args.clone()).await?,
                None => validate_default(args.clone()).await?,
            };
            if validity != Validity::Valid {
                return Ok(validity);
            }
            let previous = ids_of(args.previous_value.as_ref());
            for item in items_of(args.value.as_ref()) {
                let id = id_of(Some(item));
                if id.as_ref().is_some_and(|id| previous.contains(id)) {
                    continue;
                }
                if let Some(problem) = refusal(&args, &hierarchy, &types, item, id).await {
                    return Ok(problem.into());
                }
            }
            Ok::<_, Error>(Validity::Valid)
        }
    }));
}

fn items_of(value: Option<&Value>) -> &[Value] {
    match value {
        None | Some(Value::Null) => &[],
        Some(Value::Array(items)) => items,
        Some(item) => slice::from_ref(item),
    }
}

fn ids_of(value: Option<&Value>) -> Vec<Id> {
    let items = items_of(value).iter();
    items.filter_map(|item| id_of(Some(item))).collect()
}

async fn refusal(
    args: &ValidateArgs,
    hierarchy: &str,
    types: &str,
    item: &Value,
    id: Option<Id>,
) -> Option<String> {
    let Some(id) = id else {
        let id = item.as_object().and_then(|item| item.get("id"));
        let id = to_text(id.unwrap_or(item));
        return Some(format!("Hierarchy item with ID {id} not found"));
    };
    let mut find = FindById::new(hierarchy, id.clone())
        .depth(0)
        .override_access(args.override_access);
    find.select = Some(Select::include([types]));
    let read = &args.req.cms.operations.read;
    let Ok(Some(item)) = read.find_by_id(args.req.clone(), find).await else {
        return Some(format!("Hierarchy item with ID {id} not found"));
    };
    let allowed = texts(item.get(types));
    let own = args.entity.as_ref().map_or("undefined", EntityConfig::slug);
    if allowed.is_empty() || allowed.iter().any(|slug| slug == own) {
        return None;
    }
    Some(format!(
        "Hierarchy item \"{id}\" does not allow documents of type \"{own}\""
    ))
}
