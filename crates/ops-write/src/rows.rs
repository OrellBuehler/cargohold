use std::collections::HashSet;

use cargohold_contracts::{
    Document, DocumentExt, FieldKind, FlattenedField, SanitizedCollection, SanitizedConfig, Value,
};

pub(crate) fn with_fresh_row_ids(
    config: &SanitizedConfig,
    collection: &SanitizedCollection,
    mut data: Document,
    existing: &Document,
) -> Document {
    let fields = &collection.flattened_fields;
    let mut ids = HashSet::new();
    visit_rows(config, fields, &mut existing.clone(), false, &mut |row| {
        ids.extend(row.text("id").map(str::to_string));
    });
    visit_rows(config, fields, &mut data, false, &mut |row| {
        if row.text("id").is_some_and(|id| !ids.contains(id)) {
            row.shift_remove("id");
        }
    });
    data
}

fn visit_rows(
    config: &SanitizedConfig,
    fields: &[FlattenedField],
    data: &mut Document,
    is_localized: bool,
    visit: &mut dyn FnMut(&mut Document),
) {
    for field in fields {
        let Some(value) = field.name().and_then(|name| data.get_mut(name)) else {
            continue;
        };
        let in_localized = is_localized || field.localized;
        if matches!(field.kind, FieldKind::Group(_) | FieldKind::Tab(_)) {
            list_to_object(value);
        }
        match (&field.kind, value) {
            (FieldKind::Group(_) | FieldKind::Tab(_), Value::Object(value)) => {
                let has_locales = field.localized && !is_localized && is_by_locale(config, value);
                if has_locales {
                    for value in value.values_mut().filter_map(Value::as_object_mut) {
                        visit_rows(config, &field.fields, value, true, visit);
                    }
                } else {
                    visit_rows(config, &field.fields, value, in_localized, visit);
                }
            }
            (FieldKind::Array(_) | FieldKind::Blocks(_), value) => {
                let rows: Vec<&mut Value> = match value {
                    Value::Array(rows) => rows.iter_mut().collect(),
                    Value::Object(locales) => locales
                        .values_mut()
                        .filter_map(Value::as_array_mut)
                        .flatten()
                        .collect(),
                    _ => continue,
                };
                for row in rows {
                    list_to_object(row);
                    let Some(row) = row.as_object_mut() else {
                        continue;
                    };
                    let fields = row_fields(config, field, row);
                    visit_rows(config, fields, row, in_localized, visit);
                    visit(row);
                }
            }
            _ => {}
        }
    }
}

fn list_to_object(value: &mut Value) {
    if let Value::Array(items) = value {
        let items = std::mem::take(items).into_iter().enumerate();
        *value = items
            .map(|(index, item)| (index.to_string(), item))
            .collect::<Document>()
            .into();
    }
}

fn row_fields<'a>(
    config: &'a SanitizedConfig,
    field: &'a FlattenedField,
    row: &Document,
) -> &'a [FlattenedField] {
    if field.blocks.is_empty() {
        return &field.fields;
    }
    let block = field
        .blocks
        .iter()
        .find(|block| Some(block.slug()) == row.text("blockType"));
    block
        .and_then(|block| block.resolve(config))
        .map_or(&[], |block| &block.flattened_fields)
}

fn is_by_locale(config: &SanitizedConfig, value: &Document) -> bool {
    let is_locale = |code: &String| {
        let localization = config.localization.as_ref();
        localization.is_some_and(|localization| localization.locale(code).is_some())
    };
    !value.is_empty() && value.keys().all(is_locale)
}
