use cargohold_contracts::{FieldKind, FlattenedField, Relation, SanitizedConfig, Sort, SortKey};
use cargohold_query::field_by_path;
use mongodb::bson::{Document, doc};

use crate::{access::Access, query::Fields};

#[derive(Clone, Debug, Default)]
pub(crate) struct Order {
    pub keys: Document,
    pub lookups: Vec<Document>,
}

#[derive(Clone, Copy)]
pub(crate) struct Sorting<'b> {
    pub locale: Option<&'b str>,
    pub has_timestamps: bool,
    pub is_version: bool,
    pub is_shared: bool,
}

fn is_unique(fields: &[FlattenedField], path: &str) -> bool {
    let mut fields = fields;
    let mut segments = path.split('.').peekable();
    while let Some(segment) = segments.next() {
        let field = fields.iter().find(|field| field.name() == Some(segment));
        let Some(field) = field.filter(|field| !field.localized) else {
            return false;
        };
        if segments.peek().is_none() {
            return field.unique && field.required;
        }
        if !matches!(field.kind, FieldKind::Group(_) | FieldKind::Tab(_)) {
            return false;
        }
        fields = &field.fields;
    }
    false
}

fn block_fields<'a>(
    config: &'a SanitizedConfig,
    field: &'a FlattenedField,
) -> Vec<&'a FlattenedField> {
    let blocks = field
        .blocks
        .iter()
        .filter_map(|block| block.resolve(config));
    blocks.flat_map(|block| &block.flattened_fields).collect()
}

fn stored_path(
    config: &SanitizedConfig,
    fields: &[FlattenedField],
    locale: Option<&str>,
    path: &str,
) -> String {
    let Some(localization) = &config.localization else {
        return path.into();
    };
    let locale = locale.unwrap_or(&localization.default_locale);
    let mut segments = path.split('.').peekable();
    let mut fields: Vec<&FlattenedField> = fields.iter().collect();
    let mut stored: Vec<&str> = Vec::new();
    let mut is_localized = false;
    while let Some(segment) = segments.next() {
        stored.push(segment);
        let field = fields.iter().find(|field| field.name() == Some(segment));
        let Some(field) = field.copied() else {
            break;
        };
        if field.localized && !is_localized {
            is_localized = true;
            let given = segments.next_if(|next| localization.locale(next).is_some());
            stored.push(given.unwrap_or(locale));
        }
        fields = match &field.kind {
            FieldKind::Array(_) | FieldKind::Group(_) | FieldKind::Tab(_) => {
                field.fields.iter().collect()
            }
            FieldKind::Blocks(_) => block_fields(config, field),
            _ => break,
        };
    }
    stored.extend(segments);
    stored.join(".")
}

impl Access<'_> {
    fn related_order(
        &self,
        fields: &[FlattenedField],
        locale: Option<&str>,
        path: &str,
        previous: &str,
        lookups: &mut Vec<Document>,
    ) -> Option<String> {
        let segments: Vec<&str> = path.split('.').collect();
        let mut level = fields;
        for (index, segment) in segments.iter().enumerate() {
            let field = level.iter().find(|field| field.name() == Some(segment))?;
            if matches!(
                field.kind,
                FieldKind::Array(_) | FieldKind::Group(_) | FieldKind::Tab(_)
            ) {
                level = &field.fields;
                continue;
            }
            let rest = &segments[index + 1..];
            let Some(relation) = field.relation_to().filter(|_| !rest.is_empty()) else {
                continue;
            };
            let Relation::One(slug) = relation else {
                return None;
            };
            let related = self.storage.models.collection(slug).ok()?;
            let own = segments[..=index].join(".");
            let found = field_by_path(self.config(), fields, &own, false)?;
            let own = format!(
                "{previous}{}",
                self.localized(&found.localized_path, locale)
            );
            if rest == ["id"] {
                return Some(own);
            }
            let is_known = |field: &FlattenedField| field.name() == Some(rest[0]);
            if !related.fields.iter().any(is_known) {
                return None;
            }
            let alias = format!("__{own}");
            let lookup = doc! { "$lookup": {
                "as": &alias,
                "foreignField": "_id",
                "from": &related.collection,
                "localField": own,
            } };
            if !lookups.contains(&lookup) {
                lookups.push(lookup);
            }
            let rest = rest.join(".");
            let previous = format!("{alias}.");
            let nested = self.related_order(&related.fields, locale, &rest, &previous, lookups);
            return Some(nested.unwrap_or_else(|| {
                let path = stored_path(self.config(), &related.fields, locale, &rest);
                format!("{previous}{path}")
            }));
        }
        None
    }

    pub fn order(&self, fields: Fields<'_>, sort: Option<&Sort>, sorting: Sorting<'_>) -> Order {
        let Sorting {
            locale,
            has_timestamps,
            is_version,
            is_shared,
        } = sorting;
        let fallback = SortKey {
            path: if has_timestamps { "createdAt" } else { "id" },
            descending: true,
        };
        let given = sort.into_iter().flat_map(Sort::keys);
        let is_path = |key: &SortKey<'_>| {
            let mut segments = key.path.split('.');
            segments.all(|segment| !segment.is_empty() && !segment.starts_with('$'))
        };
        let mut keys: Vec<SortKey<'_>> = given.filter(is_path).collect();
        let is_total =
            is_shared || !is_version && keys.iter().any(|key| is_unique(fields.list, key.path));
        let has_fallback = keys.iter().any(|key| key.path == fallback.path);
        let needs_fallback = !self.storage.behavior.disables_fallback_sort && !is_total;
        if keys.is_empty() || (needs_fallback && !has_fallback) {
            keys.push(fallback);
        }
        let mut order = Order::default();
        for key in keys {
            let direction = if key.descending { -1 } else { 1 };
            let path = if key.path == "id" {
                "_id".into()
            } else {
                let lookups = &mut order.lookups;
                self.related_order(fields.list, locale, key.path, "", lookups)
                    .unwrap_or_else(|| stored_path(self.config(), fields.list, locale, key.path))
            };
            order.keys.insert(path, direction);
        }
        order
    }
}
