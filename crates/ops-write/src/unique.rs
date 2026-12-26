use cargohold_contracts::{
    Document, DocumentExt, Entity, EntityConfig, Error, Field, FieldError, FieldKind, Find, Id,
    Label, Req, Result, SanitizedConfig, SanitizedIndex, Value, Where, db, field,
};
use cargohold_fields::find_block;
use cargohold_hooks::{Validated, flatten_locale};

use crate::{Collection, db_context};

struct UniqueValue {
    label: Option<Label>,
    path: String,
    value: Value,
}

fn visible(label: Option<&Label>) -> Option<Label> {
    label
        .filter(|label| !matches!(label, Label::Hidden))
        .cloned()
}

struct Walk<'a> {
    config: &'a SanitizedConfig,
    found: Vec<UniqueValue>,
}

impl Walk<'_> {
    fn level(&mut self, fields: &[Field], data: &Document, path: &str, is_localized: bool) {
        for field in fields {
            let Some(name) = field.name().filter(|_| field.affects_data()) else {
                self.level(field.fields(), data, path, is_localized);
                continue;
            };
            let Some(value) = data.get(name).filter(|value| !value.is_null()) else {
                continue;
            };
            let path = format!("{path}{name}");
            if field.unique {
                self.found.push(UniqueValue {
                    label: visible(field.label.as_ref()),
                    path: path.clone(),
                    value: value.clone(),
                });
            }
            self.children(field, value, &format!("{path}."), is_localized);
        }
    }

    fn children(&mut self, field: &Field, value: &Value, path: &str, is_localized: bool) {
        let is_inner_localized = is_localized || field.localized;
        match (&field.kind, value) {
            (FieldKind::Group(_) | FieldKind::Tab(_), Value::Object(group)) => {
                if field.localized && !is_localized {
                    for group in group.values().filter_map(Value::as_object) {
                        self.level(field.fields(), group, path, true);
                    }
                } else {
                    self.level(field.fields(), group, path, is_localized);
                }
            }
            (FieldKind::Array(_), Value::Array(rows)) => {
                for row in rows.iter().filter_map(Value::as_object) {
                    self.level(field.fields(), row, path, is_inner_localized);
                }
            }
            (FieldKind::Blocks(kind), Value::Array(rows)) => {
                for row in rows.iter().filter_map(Value::as_object) {
                    if let Some(block) = find_block(self.config, &kind.blocks, row) {
                        self.level(&block.fields, row, path, is_inner_localized);
                    }
                }
            }
            _ => {}
        }
    }
}

fn value_at<'a>(data: &'a Document, path: &str) -> Option<&'a Value> {
    let mut segments = path.split('.');
    let mut value = data.get(segments.next()?)?;
    for segment in segments {
        value = value.as_object()?.get(segment)?;
    }
    Some(value).filter(|value| !value.is_null())
}

async fn is_taken(
    req: &Req,
    collection: &Collection,
    id: Option<&Id>,
    filter: Where,
) -> Result<bool> {
    let find = Find::new(collection.slug.as_str())
        .depth(0)
        .disable_errors(true)
        .limit(2)
        .override_access(true)
        .pagination(false)
        .trash(collection.trash)
        .filter(filter);
    let found = req.cms.operations.read.find(req.clone(), find).await?;
    Ok(found.docs.iter().any(|doc| doc.id().as_ref() != id))
}

fn is_present<'a>(value: &Value, mut path: impl Iterator<Item = &'a str> + Clone) -> bool {
    if let Value::Array(rows) = value {
        return rows.iter().any(|row| is_present(row, path.clone()));
    }
    let Some(name) = path.next() else {
        return true;
    };
    let inner = value.as_object().and_then(|value| value.get(name));
    inner.is_some_and(|value| is_present(value, path))
}

fn has_path(data: &Document, path: &str) -> bool {
    let mut path = path.split('.');
    let value = path.next().and_then(|name| data.get(name));
    value.is_some_and(|value| is_present(value, path))
}

/// MongoDB leaves documents out of an index that lack one of the required paths. `null` counts as
/// present there, but not for the operator `exists`, so stored documents are looked at.
async fn is_index_taken(
    req: &Req,
    collection: &Collection,
    id: Option<&Id>,
    index: &SanitizedIndex,
    validated: &Validated,
) -> Result<bool> {
    let required = match req.cms.db.name() {
        "mongoose" => index.require_exists.as_slice(),
        _ => &[],
    };
    let is_localized = index.fields.iter().any(|field| field.path_has_localized)
        || required.iter().any(|path| path.path_has_localized);
    let localization = req.cms.config.localization.as_ref();
    let locales: Vec<Option<&str>> = match localization {
        Some(localization) if is_localized && !required.is_empty() => {
            let locales = localization.locales.iter();
            locales.map(|locale| Some(locale.code.as_str())).collect()
        }
        _ => vec![None],
    };
    for locale in locales {
        let (req, data) = match locale {
            Some(locale) => {
                let req = req.with(|parts| parts.locale = Some(locale.into()));
                let entity = EntityConfig::Collection(collection.clone());
                let data = flatten_locale(&req, &entity, &validated.with_locales);
                (req, data)
            }
            None => (req.clone(), validated.data.clone()),
        };
        if required.iter().any(|it| !has_path(&data, &it.path)) {
            continue;
        }
        let values = index.fields.iter();
        let values = values.map(|indexed| (&indexed.path, value_at(&data, &indexed.path)));
        let has_empty = values.clone().any(|(_, value)| value.is_none());
        if has_empty && required.is_empty() {
            continue;
        }
        let filter = values.fold(Where::default(), |filter, (path, value)| {
            filter.and(field(path.as_str()).equals(value.cloned().unwrap_or_default()))
        });
        let is_indexed = |path: &str| index.fields.iter().any(|field| field.path == path);
        let is_covered = !has_empty && required.iter().all(|it| is_indexed(&it.path));
        let is_taken = if required.is_empty() || is_covered {
            is_taken(&req, collection, id, filter).await?
        } else {
            let find = db::Find {
                filter,
                locale: locale.map(Into::into),
                pagination: false,
                ..db::Find::new(collection.slug.as_str())
            };
            let found = req.cms.db.find(&db_context(&req), find).await?;
            found.docs.iter().any(|doc| {
                doc.id().as_ref() != id
                    && required.iter().all(|it| match locale {
                        Some(locale) => {
                            has_path(doc, &it.localized_path.replace("<locale>", locale))
                        }
                        None => has_path(doc, &it.path),
                    })
            })
        };
        if is_taken {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) async fn check_unique(
    req: &Req,
    collection: &Collection,
    id: Option<&Id>,
    validated: &Validated,
) -> Result<()> {
    let mut walk = Walk {
        config: &req.cms.config,
        found: Vec::new(),
    };
    walk.level(&collection.fields, &validated.data, "", false);

    let mut taken = Vec::new();
    for UniqueValue { label, path, value } in walk.found {
        let filter = field(path.as_str()).equals(value);
        if is_taken(req, collection, id, filter).await? {
            taken.push((label, path));
        }
    }
    for index in collection
        .sanitized_indexes
        .iter()
        .filter(|index| index.unique)
    {
        if is_index_taken(req, collection, id, index, validated).await? {
            let fields = index.fields.iter();
            taken.extend(fields.map(|indexed| {
                let label = visible(indexed.field.label.as_ref());
                (label, indexed.path.clone())
            }));
        }
    }

    let mut errors: Vec<FieldError> = Vec::new();
    for (label, path) in taken {
        let error = FieldError {
            label,
            locale: None,
            message: req.t("error:valueMustBeUnique"),
            path,
            table_name: None,
        };
        match errors.iter_mut().find(|known| known.path == error.path) {
            Some(known) => *known = error,
            None => errors.push(error),
        }
    }
    if errors.is_empty() {
        return Ok(());
    }
    let entity = Entity::Collection(&collection.slug);
    Err(Error::validation(&req.i18n, Some(entity), id, errors))
}
