use std::{borrow::Cow, collections::HashMap, sync::Arc};

use cargohold_contracts::{
    Error, Field, FieldKind, FlattenedField, IdType, Relation, Req, Result, SanitizedCollection,
    SanitizedConfig, number, select, text,
};

pub const MAX_SEGMENTS: usize = 100;

#[derive(Clone, Debug)]
pub struct QueryPath<'a> {
    pub collection: Option<&'a Arc<SanitizedCollection>>,
    pub field: Option<Cow<'a, FlattenedField>>,
    pub is_invalid: bool,
    pub path: String,
}

#[derive(Clone, Copy, Debug)]
pub struct Paths<'a> {
    pub config: &'a SanitizedConfig,
    pub id_type: IdType,
    pub locale: Option<&'a str>,
}

#[derive(Clone, Copy, Debug)]
pub struct PathStart<'a> {
    pub collection: Option<&'a Arc<SanitizedCollection>>,
    pub fields: &'a [FlattenedField],
    pub parent_is_localized: bool,
    pub show_hidden_fields: bool,
    pub show_hidden_related_fields: bool,
}

impl<'a> PathStart<'a> {
    pub fn new(collection: &'a Arc<SanitizedCollection>) -> Self {
        Self {
            collection: Some(collection),
            fields: &collection.flattened_fields,
            parent_is_localized: false,
            show_hidden_fields: false,
            show_hidden_related_fields: false,
        }
    }

    pub fn show_hidden_fields(self, show: bool) -> Self {
        Self {
            show_hidden_fields: show,
            show_hidden_related_fields: show,
            ..self
        }
    }
}

type Resolved = HashMap<(usize, usize, bool, bool), bool>;

pub fn is_safe_path(path: &str) -> bool {
    path.split('.').all(is_word)
}

fn is_word(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn internal<'a>(field: impl Into<Field>) -> Cow<'a, FlattenedField> {
    Cow::Owned(FlattenedField::new(field))
}

pub(crate) fn joined(path: &str, segment: &str) -> String {
    if path.is_empty() {
        segment.into()
    } else {
        format!("{path}.{segment}")
    }
}

pub(crate) fn has_nested_fields(field: &Field) -> bool {
    matches!(
        field.kind,
        FieldKind::Array(_) | FieldKind::Group(_) | FieldKind::Tab(_)
    )
}

impl<'a> Paths<'a> {
    pub fn of(req: &'a Req) -> Self {
        Self {
            config: &req.cms.config,
            id_type: req.cms.db.default_id_type(),
            locale: req.locale.as_ref().map(|locale| locale.as_str()),
        }
    }

    pub fn resolve(&self, start: PathStart<'a>, path: &str) -> Result<Vec<QueryPath<'a>>> {
        let segments: Vec<_> = path.split('.').collect();
        if segments.len() > MAX_SEGMENTS {
            return Ok(vec![QueryPath {
                collection: start.collection,
                field: None,
                is_invalid: true,
                path: path.into(),
            }]);
        }
        self.walk(start, &segments, &mut Resolved::new())
    }

    fn walk(
        &self,
        start: PathStart<'a>,
        segments: &[&str],
        resolved: &mut Resolved,
    ) -> Result<Vec<QueryPath<'a>>> {
        let localization = self.config.localization.as_ref();
        let mut current = QueryPath {
            collection: start.collection,
            field: None,
            is_invalid: false,
            path: String::new(),
        };
        let mut parent: Option<&'a FlattenedField> = None;
        let mut parent_is_localized = start.parent_is_localized;
        let mut index = 0;
        while let Some(segment) = segments.get(index).copied() {
            let is_last = index + 1 == segments.len();
            let mut path = joined(&current.path, segment);
            parent_is_localized |= parent.is_some_and(|field| field.localized);

            let mut found = None;
            if let Some(blocks) = parent.filter(|field| matches!(field.kind, FieldKind::Blocks(_)))
            {
                if segment == "blockType" {
                    current.field = Some(internal(text("blockType")));
                    current.path = path;
                    if let Some(next) = segments.get(index + 1) {
                        current.path = joined(&current.path, next);
                        current.is_invalid = true;
                    }
                    return Ok(vec![current]);
                }
                for block in &blocks.blocks {
                    let Some(block) = block.resolve(self.config) else {
                        continue;
                    };
                    let nested = PathStart {
                        fields: &block.flattened_fields,
                        parent_is_localized,
                        ..start
                    };
                    let field = nested
                        .fields
                        .iter()
                        .find(|field| field.name() == Some(segment));
                    if field.is_some() && self.resolves(nested, &segments[index..], resolved)? {
                        found = field;
                        break;
                    }
                }
            } else {
                let fields = match parent {
                    Some(parent) => &parent.fields,
                    None => start.fields,
                };
                found = fields.iter().find(|field| field.name() == Some(segment));
            }

            if path == "relationTo" {
                let options: Vec<&str> = self
                    .config
                    .collections
                    .iter()
                    .map(|collection| collection.slug.as_str())
                    .collect();
                current.field = Some(internal(select("relationTo", options)));
                current.path = path;
                return Ok(vec![current]);
            }
            if path == "globalType" && start.collection.is_none() {
                current.field = Some(internal(text("globalType")));
                current.path = path;
                return Ok(vec![current]);
            }
            let Some(field) = found else {
                if path == "id" && is_last {
                    current.field = Some(match self.id_type {
                        IdType::Number => internal(number("id")),
                        IdType::Text => internal(text("id")),
                    });
                } else {
                    current.field = None;
                    current.is_invalid = true;
                }
                current.path = path;
                return Ok(vec![current]);
            };
            current.field = Some(Cow::Borrowed(field));
            current.is_invalid |= field.hidden && !start.show_hidden_fields;

            if let Some(localization) = localization
                && field.localized
                && !parent_is_localized
            {
                let next = segments
                    .get(index + 1)
                    .filter(|next| localization.locale(next).is_some());
                if let Some(locale) = next {
                    index += 1;
                    path = joined(&path, locale);
                } else {
                    path = joined(&path, self.locale.unwrap_or("undefined"));
                }
            }
            let rest = &segments[index + 1..];

            match &field.kind {
                FieldKind::Relationship(_) | FieldKind::Upload(_)
                    if field.relation_to().is_some_and(Relation::is_polymorphic) =>
                {
                    let last = segments.last().copied();
                    let is_known = last == field.name()
                        || last.is_some_and(|last| ["relationTo", "value"].contains(&last));
                    current.path = segments.join(".");
                    if let Some(next) = segments.get(index + 1).filter(|_| !is_known) {
                        current.path = joined(&current.path, next);
                        current.is_invalid = true;
                    }
                    return Ok(vec![current]);
                }
                FieldKind::Join(_) | FieldKind::Relationship(_) | FieldKind::Upload(_) => {
                    current.path = path;
                    let mut paths = vec![current];
                    if !rest.is_empty() {
                        let related = self.related(field)?;
                        let start = PathStart {
                            show_hidden_related_fields: start.show_hidden_related_fields,
                            ..PathStart::new(related)
                                .show_hidden_fields(start.show_hidden_related_fields)
                        };
                        paths.extend(self.walk(start, rest, resolved)?);
                    }
                    return Ok(paths);
                }
                FieldKind::Json(_) | FieldKind::RichText(_) => {
                    current.is_invalid |= !segments.iter().all(|segment| is_word(segment));
                    current.path = path;
                    if !rest.is_empty() {
                        current.path = joined(&current.path, &rest.join("."));
                    }
                    return Ok(vec![current]);
                }
                _ => current.path = path,
            }
            parent = Some(field);
            index += 1;
        }
        Ok(vec![current])
    }

    fn resolves(
        &self,
        start: PathStart<'a>,
        segments: &[&str],
        resolved: &mut Resolved,
    ) -> Result<bool> {
        let key = (
            start.fields.as_ptr() as usize,
            segments.len(),
            start.parent_is_localized,
            start.show_hidden_fields,
        );
        if let Some(is_resolved) = resolved.get(&key) {
            return Ok(*is_resolved);
        }
        let paths = self.walk(start, segments, resolved)?;
        let is_resolved = paths.iter().all(|path| !path.is_invalid);
        resolved.insert(key, is_resolved);
        Ok(is_resolved)
    }

    pub fn related(&self, field: &'a FlattenedField) -> Result<&'a Arc<SanitizedCollection>> {
        let not_supported = || Error::internal("Not supported");
        let relation = match &field.kind {
            FieldKind::Join(join) => &join.collection,
            _ => field.relation_to().ok_or_else(not_supported)?,
        };
        let Relation::One(slug) = relation else {
            return Err(not_supported());
        };
        let related = self.config.collection(slug).ok_or_else(|| {
            Error::internal(format!("The collection with slug {slug} can't be found."))
        })?;
        if let FieldKind::Join(join) = &field.kind
            && let Some(target) =
                field_by_path(self.config, &related.flattened_fields, &join.on, false)
            && target
                .field
                .relation_to()
                .is_some_and(Relation::is_polymorphic)
        {
            return Err(not_supported());
        }
        Ok(related)
    }
}

#[derive(Clone, Debug)]
pub struct FieldAtPath<'a> {
    pub field: &'a FlattenedField,
    pub localized_path: String,
    pub has_localized: bool,
}

pub fn field_by_path<'a>(
    config: &'a SanitizedConfig,
    fields: &'a [FlattenedField],
    path: &str,
    include_relationships: bool,
) -> Option<FieldAtPath<'a>> {
    let segments: Vec<_> = path.split('.').collect();
    let mut fields = fields;
    let mut found: Option<FieldAtPath<'a>> = None;
    let mut index = 0;
    while let Some(segment) = segments.get(index).copied() {
        index += 1;
        let field = fields.iter().find(|field| field.name() == Some(segment))?;
        let (parent, has_localized) = match &found {
            Some(parent) => (parent.localized_path.as_str(), parent.has_localized),
            None => ("", false),
        };
        let mut localized_path = joined(parent, segment);
        if field.localized {
            localized_path.push_str(".<locale>");
        }
        let mut at = FieldAtPath {
            field,
            localized_path,
            has_localized: has_localized || field.localized,
        };
        if has_nested_fields(field) {
            fields = &field.fields;
        }
        if include_relationships && let Some(Relation::One(slug)) = field.relation_to() {
            if let Some(related) = config.collection(slug) {
                fields = &related.flattened_fields;
            }
            if segments[index..] == ["id"] {
                return Some(at);
            }
        }
        if !field.blocks.is_empty()
            && let Some(slug) = segments.get(index)
            && let Some(block) = field
                .blocks
                .iter()
                .find(|block| block.slug() == *slug)
                .and_then(|block| block.resolve(config))
        {
            index += 1;
            if index == segments.len() {
                return None;
            }
            fields = &block.flattened_fields;
            at.localized_path = joined(&at.localized_path, slug);
        }
        found = Some(at);
    }
    found
}
