use std::collections::HashSet;

use cargohold_contracts::{
    AfterReadFields, BeforeDuplicateFields, Document, DocumentExt, EntityConfig, Error, Id, Locale,
    Req, Result, Value, db, field,
};
use cargohold_fields::select_locales;
use cargohold_versions::latest_version;
use http::StatusCode;

use crate::{Collection, access_filter, delete::locale};

#[derive(Default)]
pub(crate) struct Source {
    pub doc: Document,
    pub with_locales: Document,
}

pub(crate) async fn duplicate_source(
    req: &Req,
    collection: &Collection,
    id: &Id,
    selected_locales: &[String],
    is_draft: bool,
    override_access: bool,
) -> Result<Source> {
    if collection.disable_duplicate == Some(true) {
        let message = format!(
            "The collection with slug {} cannot be duplicated.",
            collection.slug
        );
        return Err(Error::api(message, StatusCode::BAD_REQUEST));
    }

    let mut missing = Error::not_found(&req.i18n);
    let mut filter = field("id").equals(id.clone());
    if !override_access {
        let rule = collection.access.read.as_ref();
        if let Some(access) = access_filter(req, collection, rule, Some(id), None).await? {
            missing = Error::forbidden(&req.i18n);
            filter = filter.and(access);
        }
    }
    let found = db::FindOne {
        locale: locale(req),
        filter,
        ..db::FindOne::new(collection.slug.as_str())
    };
    let Some(mut with_locales) = latest_version(req, collection, id, found).await? else {
        return Err(missing);
    };

    if !selected_locales.is_empty() {
        let config = &req.cms.config;
        with_locales = select_locales(config, &collection.fields, with_locales, selected_locales);
    }
    let fields = &req.cms.operations.fields;
    let entity = EntityConfig::Collection(collection.clone());
    if !override_access {
        let args = AfterReadFields {
            draft: is_draft,
            flatten_locales: false,
            locale: Some(Locale::All),
            show_hidden_fields: true,
            trigger_hooks: false,
            ..AfterReadFields::new(entity.clone(), with_locales.clone())
        };
        let readable = fields.after_read(req.clone(), args).await?;
        remove_missing_values(&mut with_locales, readable);
    }
    with_locales.shift_remove("createdAt");
    with_locales.shift_remove("id");

    let args = BeforeDuplicateFields {
        entity: entity.clone(),
        id: Some(id.clone()),
        doc: with_locales,
        override_access,
    };
    let with_locales = fields.before_duplicate(req.clone(), args).await?;
    let args = AfterReadFields {
        draft: is_draft,
        locale: req.locale.clone(),
        override_access: true,
        show_hidden_fields: true,
        ..AfterReadFields::new(entity, with_locales.clone())
    };
    let doc = fields.after_read(req.clone(), args).await?;
    Ok(Source { doc, with_locales })
}

fn remove_missing_values(doc: &mut Document, mut readable: Document) {
    doc.retain(|key, value| {
        let Some(readable) = readable.get_mut(key).map(Value::take) else {
            return false;
        };
        match (value, readable) {
            (Value::Array(rows), Value::Array(readable)) => remove_missing_rows(rows, readable),
            (Value::Object(value), Value::Object(readable)) => {
                remove_missing_values(value, readable);
            }
            _ => {}
        }
        true
    });
}

fn unique_ids(rows: &[Value]) -> Option<Vec<Id>> {
    let ids: Option<Vec<_>> = rows
        .iter()
        .map(|row| row.as_object().and_then(DocumentExt::id))
        .collect();
    ids.filter(|ids| ids.iter().collect::<HashSet<_>>().len() == ids.len())
}

fn remove_missing_rows(rows: &mut Vec<Value>, mut readable: Vec<Value>) {
    if let (Some(ids), Some(readable_ids)) = (unique_ids(rows), unique_ids(&readable)) {
        let mut ids = ids.into_iter();
        rows.retain_mut(|row| {
            let index = ids
                .next()
                .and_then(|id| readable_ids.iter().position(|readable| *readable == id));
            let Some(index) = index else { return false };
            remove_from_row(row, readable[index].take());
            true
        });
    } else if rows.len() == readable.len() {
        for (row, readable) in rows.iter_mut().zip(readable) {
            remove_from_row(row, readable);
        }
    } else {
        *rows = std::mem::take(&mut readable);
    }
}

fn remove_from_row(row: &mut Value, readable: Value) {
    if let (Value::Object(row), Value::Object(readable)) = (row, readable) {
        remove_missing_values(row, readable);
    }
}
