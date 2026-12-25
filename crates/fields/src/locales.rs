use std::sync::LazyLock;

use cargohold_contracts::{Block, BlockRef, Document, Field, FieldKind, SanitizedConfig, Value};

pub fn find_block<'a>(
    config: &'a SanitizedConfig,
    blocks: &'a [BlockRef],
    row: &Document,
) -> Option<&'a Block> {
    let slug = row.get("blockType")?.as_str()?;
    blocks.iter().find_map(|block| match block {
        BlockRef::Slug(own) if own == slug => config.block(slug).map(|block| &block.block),
        BlockRef::Block(block) if block.slug == slug => Some(&**block),
        _ => None,
    })
}

pub fn select_locales(
    config: &SanitizedConfig,
    fields: &[Field],
    mut doc: Document,
    locales: &[String],
) -> Document {
    let walk = Walk { config, locales };
    let mut result = Document::new();
    walk.level(fields, &mut doc, &mut result, false);
    result
}

struct Walk<'a> {
    config: &'a SanitizedConfig,
    locales: &'a [String],
}

impl Walk<'_> {
    fn level(
        &self,
        fields: &[Field],
        doc: &mut Document,
        result: &mut Document,
        is_localized: bool,
    ) {
        for field in fields {
            let Some(name) = field.name().filter(|_| field.affects_data()) else {
                self.level(field.fields(), doc, result, is_localized);
                continue;
            };
            let Some(value) = doc.shift_remove(name) else {
                continue;
            };
            if !field.localized || is_localized {
                result.insert(name.into(), self.value(field, value, is_localized));
                continue;
            }
            if let Value::Object(mut values) = value {
                let selected = self.locales.iter().filter_map(|locale| {
                    let value = values.shift_remove(locale)?;
                    Some((locale.clone(), self.value(field, value, true)))
                });
                result.insert(name.into(), selected.collect::<Document>().into());
            }
        }
    }

    fn row(&self, fields: &[Field], mut doc: Document, is_localized: bool) -> Document {
        let mut result = Document::new();
        self.level(fields, &mut doc, &mut result, is_localized);
        result
    }

    fn value(&self, field: &Field, value: Value, is_localized: bool) -> Value {
        match (&field.kind, value) {
            (FieldKind::Array(_), Value::Array(rows)) => rows
                .into_iter()
                .map(|row| match row {
                    Value::Object(row) => self.row(field.fields(), row, is_localized).into(),
                    row => row,
                })
                .collect(),
            (FieldKind::Blocks(kind), Value::Array(rows)) => rows
                .into_iter()
                .map(|row| match row {
                    Value::Object(row) => self.block(&kind.blocks, row, is_localized).into(),
                    row => row,
                })
                .collect(),
            (FieldKind::Group(_) | FieldKind::Tab(_), Value::Object(group)) => {
                self.row(field.fields(), group, is_localized).into()
            }
            (_, value) => value,
        }
    }

    fn block(&self, blocks: &[BlockRef], mut row: Document, is_localized: bool) -> Document {
        let Some(block) = find_block(self.config, blocks, &row) else {
            return row;
        };
        let mut result = Document::new();
        self.level(&block.fields, &mut row, &mut result, is_localized);
        for key in ["blockType", "id", "blockName"] {
            if let Some(value) = row.shift_remove(key) {
                result.insert(key.into(), value);
            }
        }
        result
    }
}

pub struct MergeLocales<'a> {
    pub config: &'a SanitizedConfig,
    pub kept: Option<&'a [String]>,
    pub updated: &'a [String],
}

impl MergeLocales<'_> {
    pub fn merge(&self, fields: &[Field], new: &Document, stored: &Document) -> Document {
        let mut result = stored.clone();
        self.level(fields, new, stored, &mut result);
        result
    }

    fn level(&self, fields: &[Field], new: &Document, stored: &Document, result: &mut Document) {
        for field in fields {
            let Some(name) = field.name().filter(|_| field.affects_data()) else {
                self.level(field.fields(), new, stored, result);
                continue;
            };
            let Some(value) = new.get(name) else {
                continue;
            };
            let old = stored.get(name);
            let value = match field.localized {
                true => self.locales(field, value, old),
                false => self.value(field, value, old),
            };
            if let Some(value) = value {
                result.insert(name.into(), value);
            }
        }
    }

    fn locales(&self, field: &Field, new: &Value, stored: Option<&Value>) -> Option<Value> {
        let new = new.as_object()?;
        let mut merged = stored
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        if let Some(kept) = self.kept {
            merged.retain(|locale, _| kept.contains(locale));
        }
        let is_group = matches!(field.kind, FieldKind::Group(_) | FieldKind::Tab(_));
        for locale in self.updated {
            if let Some(value) = new.get(locale)
                && (!is_group || value.is_object() || value.is_array() || value.is_null())
            {
                merged.insert(locale.clone(), value.clone());
            }
        }
        Some(merged.into())
    }

    fn value(&self, field: &Field, new: &Value, stored: Option<&Value>) -> Option<Value> {
        let empty = Document::new();
        let object = |value: Option<&Value>| value.and_then(Value::as_object).cloned();
        match (&field.kind, new) {
            (FieldKind::Array(_) | FieldKind::Blocks(_), Value::Array(rows)) => {
                let rows = rows.iter().enumerate().map(|(index, row)| {
                    let Value::Object(row) = row else {
                        return row.clone();
                    };
                    let old = object(stored.and_then(|rows| rows.get(index))).unwrap_or_default();
                    let FieldKind::Blocks(kind) = &field.kind else {
                        return self.merge(field.fields(), row, &old).into();
                    };
                    let Some(block) = find_block(self.config, &kind.blocks, row) else {
                        return row.clone().into();
                    };
                    let mut merged = self.merge(&block.fields, row, &old);
                    for key in ["blockType", "id", "blockName"] {
                        match row.get(key) {
                            Some(value) => merged.insert(key.into(), value.clone()),
                            None => merged.shift_remove(key),
                        };
                    }
                    merged.into()
                });
                Some(rows.collect())
            }
            (FieldKind::Array(_) | FieldKind::Blocks(_), Value::Null) => Some(Value::Null),
            (FieldKind::Array(_) | FieldKind::Blocks(_), _) => None,
            (FieldKind::Group(_) | FieldKind::Tab(_), Value::Object(group)) => {
                let old = stored.and_then(Value::as_object).unwrap_or(&empty);
                Some(self.merge(field.fields(), group, old).into())
            }
            (FieldKind::Group(_) | FieldKind::Tab(_), _) => None,
            _ => Some(new.clone()),
        }
    }
}

pub fn has_shared_change(
    config: &SanitizedConfig,
    fields: &[Field],
    old: &Document,
    new: &Document,
) -> bool {
    fields.iter().any(|field| {
        if field.virtual_field.is_some() || field.localized {
            return false;
        }
        let Some(name) = field.name().filter(|_| field.affects_data()) else {
            return has_shared_change(config, field.fields(), old, new);
        };
        let (old, new) = (old.get(name), new.get(name));
        match &field.kind {
            FieldKind::Array(_) | FieldKind::Blocks(_) => {
                has_row_change(config, field, items(old), items(new))
            }
            FieldKind::Group(_) | FieldKind::Tab(_) => {
                has_shared_change(config, field.fields(), object(old), object(new))
            }
            _ => old != new,
        }
    })
}

fn items(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn object(value: Option<&Value>) -> &Document {
    static EMPTY: LazyLock<Document> = LazyLock::new(Document::new);
    value.and_then(Value::as_object).unwrap_or(&EMPTY)
}

fn has_row_change(config: &SanitizedConfig, field: &Field, old: &[Value], new: &[Value]) -> bool {
    let block_keys = match &field.kind {
        FieldKind::Blocks(_) => ["blockType", "blockName"].as_slice(),
        _ => &[],
    };
    old.len() != new.len()
        || old.iter().zip(new).any(|(old, new)| {
            let (old, new) = (object(Some(old)), object(Some(new)));
            let differs = |key: &&str| {
                old.get(*key).unwrap_or(&Value::Null) != new.get(*key).unwrap_or(&Value::Null)
            };
            if differs(&"id") || block_keys.iter().any(differs) {
                return true;
            }
            let fields = match &field.kind {
                FieldKind::Blocks(kind) => {
                    find_block(config, &kind.blocks, new).map_or(&[][..], |block| &block.fields)
                }
                _ => field.fields(),
            };
            let is_compared = |field: &&Field| {
                let name = field.name().filter(|_| field.affects_data());
                name.is_none_or(|name| {
                    name != "id" && (name != "blockName" || block_keys.is_empty())
                })
            };
            let fields: Vec<_> = fields.iter().filter(is_compared).cloned().collect();
            has_shared_change(config, &fields, old, new)
        })
}
