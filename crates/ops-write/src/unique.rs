use cargohold_contracts::{
    Document, DocumentExt, Entity, Error, Field, FieldError, FieldKind, Find, Id, Label, Req,
    Result, SanitizedConfig, Value, Where, field,
};
use cargohold_fields::find_block;

use crate::Collection;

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

pub(crate) async fn check_unique(
    req: &Req,
    collection: &Collection,
    id: Option<&Id>,
    data: &Document,
) -> Result<()> {
    let mut walk = Walk {
        config: &req.cms.config,
        found: Vec::new(),
    };
    walk.level(&collection.fields, data, "", false);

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
        let filters = index.fields.iter().map(|indexed| {
            let value = value_at(data, &indexed.path)?;
            Some(field(indexed.path.as_str()).equals(value.clone()))
        });
        let Some(filters) = filters.collect::<Option<Vec<Where>>>() else {
            continue;
        };
        let filter = filters.into_iter().fold(Where::default(), Where::and);
        if is_taken(req, collection, id, filter).await? {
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
