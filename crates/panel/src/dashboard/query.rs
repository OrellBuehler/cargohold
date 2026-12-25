use std::collections::HashSet;

use cargohold_contracts::{
    Document, Element, Field, FieldKind, Find, Req, Sort, Value, Virtual, Where, document, json,
};
use cargohold_fields::js::{is_truthy, to_text};
use serde::Deserialize;
use tracing::error;

use crate::component::panel;

struct Paths {
    filterable: HashSet<String>,
    related: HashSet<String>,
    sortable: HashSet<String>,
}

fn join(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.into()
    } else {
        format!("{parent}.{name}")
    }
}

impl Paths {
    fn new(fields: &[Field]) -> Self {
        let base = || ["createdAt", "id", "updatedAt"].map(str::to_owned).into();
        let mut paths = Self {
            filterable: base(),
            related: HashSet::new(),
            sortable: base(),
        };
        paths.add(fields, "", true);
        paths
    }

    fn add(&mut self, fields: &[Field], parent: &str, can_sort: bool) {
        for field in fields {
            let virtual_path = match &field.virtual_field {
                Some(Virtual::Unstored(true)) => continue,
                Some(Virtual::Path(path)) => Some(path.as_str()),
                _ => None,
            };
            let name = field.name();
            match &field.kind {
                FieldKind::Tabs(tabs) => {
                    for tab in &tabs.tabs {
                        let path = tab
                            .name()
                            .map_or_else(|| parent.into(), |name| join(parent, name));
                        self.add(tab.fields(), &path, can_sort);
                    }
                }
                FieldKind::Collapsible(_) | FieldKind::Row(_) => {
                    self.add(field.fields(), parent, can_sort);
                }
                FieldKind::Group(_) => {
                    let path = name.map_or_else(|| parent.into(), |name| join(parent, name));
                    self.add(field.fields(), &path, can_sort);
                }
                FieldKind::Array(_) => {
                    self.add(
                        field.fields(),
                        &join(parent, name.unwrap_or_default()),
                        false,
                    );
                }
                FieldKind::Blocks(_) => {}
                kind => {
                    let Some(name) = virtual_path.or(name) else {
                        continue;
                    };
                    let path = join(parent, name);
                    let is_related = matches!(
                        kind,
                        FieldKind::Join(_) | FieldKind::Relationship(_) | FieldKind::Upload(_)
                    );
                    let is_sortable = matches!(
                        kind,
                        FieldKind::Text(_)
                            | FieldKind::Textarea(_)
                            | FieldKind::Code(_)
                            | FieldKind::Json(_)
                            | FieldKind::Number(_)
                            | FieldKind::Email(_)
                            | FieldKind::Slug(_)
                            | FieldKind::Radio(_)
                            | FieldKind::Select(_)
                            | FieldKind::Date(_)
                    );
                    if is_related {
                        self.related.insert(path.clone());
                    }
                    if can_sort && is_sortable {
                        self.sortable.insert(path.clone());
                    }
                    self.filterable.insert(path);
                }
            }
        }
    }

    fn can_filter(&self, path: &str) -> bool {
        let mut ends = path.match_indices('.').map(|(end, _)| end);
        self.filterable.contains(path)
            || self.related.contains(path)
            || ends.any(|end| self.related.contains(&path[..end]))
    }
}

fn filter_paths<'a>(filter: &'a Value, paths: &mut Vec<&'a str>) {
    match filter {
        Value::Array(filters) => filters
            .iter()
            .for_each(|filter| filter_paths(filter, paths)),
        Value::Object(filter) => {
            for (key, value) in filter {
                if key == "and" || key == "or" {
                    filter_paths(value, paths);
                } else if !paths.contains(&key.as_str()) {
                    paths.push(key);
                }
            }
        }
        _ => {}
    }
}

fn value_at<'a>(doc: &'a Document, path: &str) -> Option<&'a Value> {
    let (first, rest) = path.split_once('.').unwrap_or((path, ""));
    let value = doc.get(first)?;
    if rest.is_empty() {
        Some(value)
    } else {
        value_at(value.as_object()?, rest)
    }
}

pub(crate) async fn widget(req: &Req, data: &Document) -> Element {
    let text = |key: &str| {
        data.get(key)
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
    };
    let slug = text("relatedCollection");
    let sort_field = text("sortField");
    let collection = slug.and_then(|slug| req.cms.config.collection(slug));
    let title = text("title").map(str::to_owned).or_else(|| {
        let labels = collection?.labels.as_ref()?;
        labels.plural.resolve(&req.i18n)
    });
    let title = title.unwrap_or_else(|| req.t("dashboard:widgetTitleFallback"));
    let widget = panel("CollectionQueryWidget").prop("title", title);
    let failed = |errors: Vec<String>| widget.clone().prop("errors", json!(errors));

    let Some(slug) = slug else {
        return failed(vec![req.t("dashboard:widgetCollectionRequired")]);
    };
    let translated =
        |key: &str, field: &str| req.t_with(key, &document! { "collection": slug, "field": field });
    let Some(collection) = collection else {
        return failed(vec![translated("dashboard:widgetInvalidCollection", "")]);
    };
    let paths = Paths::new(&collection.fields);
    let mut errors = Vec::new();
    if let Some(field) = sort_field {
        if !paths.filterable.contains(field) {
            errors.push(translated("dashboard:widgetInvalidSortField", field));
        } else if !paths.sortable.contains(field) {
            errors.push(translated("dashboard:widgetNonSortableSortField", field));
        }
    }
    let filter = data.get("where").filter(|filter| is_truthy(Some(filter)));
    let mut filtered = Vec::new();
    if let Some(filter) = filter {
        filter_paths(filter, &mut filtered);
    }
    let unknown = filtered.into_iter().filter(|path| !paths.can_filter(path));
    errors.extend(unknown.map(|path| translated("dashboard:widgetInvalidFilterField", path)));
    if !errors.is_empty() {
        return failed(errors);
    }

    let limit = data.get("limit").and_then(Value::as_f64);
    let limit = limit.map_or(5, |limit| limit.floor().clamp(1.0, 25.0) as i64);
    let filter = filter.map(Where::deserialize).transpose();
    let found = match filter {
        Ok(filter) => {
            let mut find = Find::new(slug).depth(0).limit(limit);
            find.filter = filter.unwrap_or_default();
            find.sort = sort_field.map(|field| {
                let is_ascending =
                    text("sortDirection").is_some_and(|direction| direction != "desc");
                let sign = if is_ascending { "" } else { "-" };
                Sort::from(format!("{sign}{field}").as_str())
            });
            req.cms.operations.read.find(req.clone(), find).await
        }
        Err(error) => Err(error.into()),
    };
    let docs = match found {
        Ok(found) => found.docs,
        Err(error) => {
            error!("CollectionQueryWidget: failed to query collection \"{slug}\": {error}");
            return failed(vec![req.t("dashboard:widgetQueryError")]);
        }
    };
    let title_path = collection.admin.use_as_title.as_deref().unwrap_or("id");
    let items = docs.iter().map(|doc| {
        let id = doc.get("id").cloned().unwrap_or_default();
        let label = value_at(doc, title_path).and_then(Value::as_str);
        let label = label.filter(|label| !label.is_empty());
        let label = label.map_or_else(|| to_text(&id), str::to_owned);
        let value = match sort_field {
            Some(field) => value_at(doc, field),
            None => [doc.get("updatedAt"), doc.get("createdAt")]
                .into_iter()
                .flatten()
                .find(|date| is_truthy(Some(date))),
        };
        let value = value.filter(|value| !value.is_object() && !value.is_array());
        json!({ "id": id, "label": label, "value": value })
    });
    let items: Value = items.collect();
    widget.prop("collectionSlug", slug).prop("items", items)
}
