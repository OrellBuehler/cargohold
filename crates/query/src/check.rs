use std::{collections::HashMap, mem, sync::Arc};

use cargohold_contracts::{
    Access, AccessArgs, BoxFuture, Clause, Condition, EntityConfig, Error, FieldAccessArgs,
    FieldKind, FlattenedField, IdType, Operator, Relation, Req, Result, SanitizedCollection,
    SanitizedGlobal, Sort, Value, Virtual, Where, execute_access, field,
};
use cargohold_fields::js::to_number;

use crate::{
    filter::{
        is_many, is_nested_query, many_related, prefix_paths, resolve_virtual_fields,
        takes_nested_query,
    },
    paths::{MAX_SEGMENTS, PathStart, Paths, QueryPath, is_safe_path, joined},
};

#[derive(Clone, Copy, Debug)]
pub enum Queried<'a> {
    Collection(&'a Arc<SanitizedCollection>),
    Global(&'a Arc<SanitizedGlobal>),
}

impl<'a> Queried<'a> {
    fn fields(self) -> &'a [FlattenedField] {
        match self {
            Self::Collection(collection) => &collection.flattened_fields,
            Self::Global(global) => &global.flattened_fields,
        }
    }

    fn collection(self) -> Option<&'a Arc<SanitizedCollection>> {
        match self {
            Self::Collection(collection) => Some(collection),
            Self::Global(_) => None,
        }
    }

    fn entity(self) -> EntityConfig {
        match self {
            Self::Collection(collection) => EntityConfig::Collection(collection.clone()),
            Self::Global(global) => EntityConfig::Global(global.clone()),
        }
    }

    fn slug(self) -> &'a str {
        match self {
            Self::Collection(collection) => &collection.slug,
            Self::Global(global) => &global.slug,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Scope<'a> {
    pub queried: Queried<'a>,
    pub version_fields: Option<&'a [FlattenedField]>,
    pub is_polymorphic_join: bool,
}

impl<'a> Scope<'a> {
    pub fn new(queried: Queried<'a>) -> Self {
        Self {
            queried,
            version_fields: None,
            is_polymorphic_join: false,
        }
    }

    pub fn versions(queried: Queried<'a>, fields: &'a [FlattenedField]) -> Self {
        Self {
            version_fields: Some(fields),
            ..Self::new(queried)
        }
    }

    fn start(&self, show_hidden_fields: bool, show_hidden_related_fields: bool) -> PathStart<'a> {
        PathStart {
            collection: self.queried.collection(),
            fields: self.version_fields.unwrap_or_else(|| self.queried.fields()),
            parent_is_localized: false,
            show_hidden_fields,
            show_hidden_related_fields,
        }
    }
}

impl<'a> From<&'a Arc<SanitizedCollection>> for Scope<'a> {
    fn from(collection: &'a Arc<SanitizedCollection>) -> Self {
        Self::new(Queried::Collection(collection))
    }
}

impl<'a> From<&'a Arc<SanitizedGlobal>> for Scope<'a> {
    fn from(global: &'a Arc<SanitizedGlobal>) -> Self {
        Self::new(Queried::Global(global))
    }
}

pub struct QueryCheck<'a> {
    req: &'a Req,
    paths: Paths<'a>,
    override_access: bool,
    show_hidden_fields: bool,
    collection_access: HashMap<&'a str, Access>,
    global_access: HashMap<&'a str, Access>,
    errors: Vec<String>,
    failure: Option<Error>,
}

struct Checked {
    value: Option<Value>,
    related_access: Option<Where>,
    required: Vec<Where>,
}

impl Checked {
    fn unchanged(value: Value) -> Self {
        Self {
            value: Some(value),
            related_access: None,
            required: Vec::new(),
        }
    }
}

impl<'a> QueryCheck<'a> {
    pub fn new(req: &'a Req, override_access: bool) -> Self {
        Self {
            req,
            paths: Paths::of(req),
            override_access,
            show_hidden_fields: false,
            collection_access: HashMap::new(),
            global_access: HashMap::new(),
            errors: Vec::new(),
            failure: None,
        }
    }

    pub fn show_hidden_fields(mut self, show: bool) -> Self {
        self.show_hidden_fields = show;
        self
    }

    pub fn with_access(mut self, collection: &'a SanitizedCollection, access: Access) -> Self {
        self.collection_access.insert(&collection.slug, access);
        self
    }

    pub async fn filter(&mut self, scope: impl Into<Scope<'a>>, filter: Where) -> Result<Where> {
        let checked = self.walk(scope.into(), filter).await?;
        let errors = mem::take(&mut self.errors);
        let failure = self.failure.take();
        if !errors.is_empty() {
            return Err(Error::query(errors));
        }
        failure.map_or(Ok(checked), Err)
    }

    pub async fn sort(&mut self, scope: impl Into<Scope<'a>>, sort: Option<&Sort>) -> Result<()> {
        let Some(sort) = sort.filter(|_| !self.override_access) else {
            return Ok(());
        };
        let scope = scope.into();
        let mut conditions: Vec<Clause> = Vec::new();
        for key in sort.keys() {
            let path = key.path.replace("__", ".");
            if path == "id" || path == "_id" {
                continue;
            }
            let paths = self.paths.resolve(scope.start(true, true), &path)?;
            if paths.iter().all(|path| !path.is_invalid) {
                conditions.extend(field(path).exists(true).0);
            }
        }
        self.filter(scope, Where(conditions)).await?;
        Ok(())
    }

    fn walk<'b>(&'b mut self, scope: Scope<'a>, filter: Where) -> BoxFuture<'b, Result<Where>> {
        Box::pin(async move {
            let mut clauses = Vec::with_capacity(filter.0.len());
            let mut required = Vec::new();
            for clause in filter.0 {
                match clause {
                    Clause::And(filters) => {
                        clauses.push(Clause::And(self.walk_all(scope, filters).await?));
                    }
                    Clause::Or(filters) => {
                        clauses.push(Clause::Or(self.walk_all(scope, filters).await?));
                    }
                    Clause::Field(condition) => {
                        let (condition, added) = self.condition(scope, condition).await?;
                        clauses.extend(condition.map(Clause::Field));
                        required.extend(added);
                    }
                    Clause::Invalid(path) => self.errors.push(path),
                }
            }
            if !required.is_empty() {
                clauses.push(Clause::And(required));
            }
            Ok(Where(clauses))
        })
    }

    async fn walk_all(&mut self, scope: Scope<'a>, filters: Vec<Where>) -> Result<Vec<Where>> {
        let mut checked = Vec::with_capacity(filters.len());
        for filter in filters {
            checked.push(self.walk(scope, filter).await?);
        }
        Ok(checked)
    }

    async fn condition(
        &mut self,
        scope: Scope<'a>,
        condition: Condition,
    ) -> Result<(Option<Condition>, Vec<Where>)> {
        let path = condition.path;
        let normalized = if path == "_id" {
            "id".into()
        } else {
            path.replace("__", ".")
        };
        let mut paths = Vec::new();
        if normalized != "id" && !condition.operators.is_empty() {
            let show = self.override_access || self.show_hidden_fields;
            let start = scope.start(show, self.show_hidden_fields);
            match self.paths.resolve(start, &normalized) {
                Ok(resolved) => paths = resolved,
                Err(error) => {
                    self.failure.get_or_insert(error);
                    return Ok((None, Vec::new()));
                }
            }
        }
        let is_join = paths.first().is_some_and(|first| {
            first.path == path
                && first
                    .field
                    .as_ref()
                    .is_some_and(|field| matches!(field.kind, FieldKind::Join(_)))
        });
        let mut checked = Condition::new(
            if is_join {
                format!("{path}.id")
            } else {
                path.clone()
            },
            Vec::with_capacity(condition.operators.len()),
        );
        let is_empty = condition.operators.is_empty();
        let mut required = Vec::new();
        for (operator, value) in condition.operators {
            let result = self
                .operator(scope, &path, paths.clone(), operator, value)
                .await?;
            checked
                .operators
                .extend(result.value.map(|value| (operator, value)));
            checked.related_access = checked.related_access.or(result.related_access);
            required.extend(result.required);
        }
        let is_kept = is_empty || !checked.operators.is_empty();
        Ok((is_kept.then_some(checked), required))
    }

    async fn operator(
        &mut self,
        scope: Scope<'a>,
        incoming: &str,
        mut paths: Vec<QueryPath<'a>>,
        operator: Operator,
        mut value: Value,
    ) -> Result<Checked> {
        let only_field = match paths.as_slice() {
            [path] => path.field.as_deref(),
            _ => None,
        };
        let related = only_field.and_then(|field| many_related(self.paths.config, field));
        let nested = related.filter(|_| takes_nested_query(operator) && is_nested_query(&value));

        let has_nested = is_nested_query(&value)
            || value
                .as_array()
                .is_some_and(|items| items.iter().any(is_nested_query));
        let is_text_search = matches!(
            operator,
            Operator::Contains | Operator::Like | Operator::NotLike
        );
        if is_text_search && has_nested && nested.is_none() {
            self.errors.push(incoming.into());
            return Ok(Checked::unchanged(value));
        }

        let mut related_access = None;
        if let Some(related) = nested {
            let mut access = Access::Allow;
            if !self.override_access {
                access = self.collection_access(related).await?;
                if access.is_denied() {
                    self.errors.push(incoming.into());
                    return Ok(Checked::unchanged(value));
                }
            }
            let mut filter = self.walk(related.into(), Where::from(value)).await?;
            if let Some(access) = self.related_filter(related, access) {
                filter = filter.and(access.clone());
                related_access = Some(access);
            }
            value = filter.into();
        }

        if let [.., relation, last] = paths.as_slice()
            && last.path == "id"
            && relation.field.as_ref().is_some_and(|field| {
                field
                    .relation_to()
                    .is_some_and(|relation| !relation.is_polymorphic())
            })
        {
            paths.pop();
        }

        let mut accesses = Vec::with_capacity(paths.len());
        for (index, path) in paths.iter().enumerate() {
            let mut access = None;
            if path.is_invalid {
                let is_unknown_join_field = scope.is_polymorphic_join
                    && path.field.is_none()
                    && is_safe_path(incoming)
                    && incoming.split('.').count() <= MAX_SEGMENTS;
                if !is_unknown_join_field {
                    self.errors.push(path.path.clone());
                }
            } else if let Some(field) = path.field.as_deref() {
                if field.virtual_field == Some(Virtual::Unstored(true)) {
                    self.errors.push(path.path.clone());
                }
                let is_join_target = scope.is_polymorphic_join && path.path == "relationTo";
                if !self.override_access && !is_join_target {
                    if let Some(collection) = path.collection {
                        let is_secret = ["hash", "salt"].contains(&incoming)
                            && collection
                                .auth
                                .get()
                                .is_some_and(|auth| !auth.disable_local_strategy.is_enabled());
                        if is_secret {
                            self.errors.push(incoming.into());
                        }
                        if index > 0 {
                            let rule = self.collection_access(collection).await?;
                            access = self.related_filter(collection, rule);
                        }
                    }
                    self.check_field_access(scope, path, field).await?;
                }
            }
            accesses.push(access);
        }

        let mut fits_none = false;
        if let Some(joined) = paths.last().and_then(|path| self.joined_collection(path))
            && !self.override_access
        {
            let rule = self.collection_access(joined).await?;
            if rule.is_denied() {
                self.errors.push(incoming.into());
            }
            if let Some(access) = self.related_filter(joined, rule) {
                let id_type = joined.custom_id_type.unwrap_or(self.paths.id_type);
                fits_none = is_met_by_no_id(operator, &value, id_type);
                paths.push(QueryPath {
                    collection: Some(joined),
                    field: None,
                    is_invalid: false,
                    path: "id".into(),
                });
                accesses.push(Some(access));
            }
        }

        if nested.is_none()
            && let [_, _, nested @ ..] = paths.as_slice()
            && nested.iter().any(|path| !path.is_invalid)
            && let Some(last) = nested.last()
            && let Some(collection) = last.collection
        {
            let filter = field(&last.path).is(operator, value.clone());
            self.walk(collection.into(), filter).await?;
        }

        let relations = &paths[..paths.len().saturating_sub(1)];
        let is_scoped = accesses.iter().any(Option::is_some)
            && relations
                .iter()
                .any(|path| path.field.as_deref().is_some_and(is_many));
        if is_scoped {
            return Ok(Checked {
                value: None,
                related_access: None,
                required: vec![restrict_related(
                    &paths, accesses, operator, value, fits_none,
                )],
            });
        }
        let mut required = Vec::new();
        let mut relation = String::new();
        for (path, access) in paths.iter().zip(accesses) {
            required.extend(access.map(|access| prefix_paths(access, &relation)));
            relation = joined(&relation, &path.path);
        }
        Ok(Checked {
            value: Some(value),
            related_access,
            required,
        })
    }

    fn joined_collection(&self, path: &QueryPath<'a>) -> Option<&'a Arc<SanitizedCollection>> {
        match &path.field.as_deref()?.kind {
            FieldKind::Join(join) => match &join.collection {
                Relation::One(slug) => self.paths.config.collection(slug),
                Relation::Many(_) => None,
            },
            _ => None,
        }
    }

    fn related_filter(&self, collection: &SanitizedCollection, access: Access) -> Option<Where> {
        let filter = access.filter()?;
        Some(resolve_virtual_fields(
            self.paths.config,
            &collection.flattened_fields,
            filter,
        ))
    }

    async fn collection_access(&mut self, collection: &'a SanitizedCollection) -> Result<Access> {
        if let Some(access) = self.collection_access.get(collection.slug.as_str()) {
            return Ok(access.clone());
        }
        let args = AccessArgs::new(self.req, &collection.slug);
        let access = execute_access(collection.access.read.as_ref(), args, true).await?;
        self.collection_access
            .insert(&collection.slug, access.clone());
        Ok(access)
    }

    async fn can_read(&mut self, queried: Queried<'a>) -> Result<bool> {
        let access = match queried {
            Queried::Collection(collection) => self.collection_access(collection).await?,
            Queried::Global(global) => match self.global_access.get(queried.slug()) {
                Some(access) => access.clone(),
                None => {
                    let args = AccessArgs::new(self.req, &global.slug);
                    let access = execute_access(global.access.read.as_ref(), args, true).await?;
                    self.global_access.insert(queried.slug(), access.clone());
                    access
                }
            },
        };
        Ok(!access.is_denied())
    }

    async fn check_field_access(
        &mut self,
        scope: Scope<'a>,
        path: &QueryPath<'a>,
        field: &FlattenedField,
    ) -> Result<()> {
        let mut field_path = path.path.as_str();
        if let Some(locale) = self.paths.locale {
            field_path = field_path
                .strip_suffix(locale)
                .and_then(|path| path.strip_suffix('.'))
                .unwrap_or(field_path);
        }
        let mut field_path = field_path.to_string();
        if field.relation_to().is_some_and(Relation::is_polymorphic) {
            field_path = field_path.replacen(".value", "", 1);
        }
        let mut segments: Vec<&str> = field_path.split('.').collect();
        if scope.version_fields.is_some()
            && ["latest", "parent", "snapshot", "version"].contains(&segments[0])
        {
            segments.remove(0);
        }
        if segments.is_empty() {
            return Ok(());
        }
        let queried = path.collection.map_or(scope.queried, Queried::Collection);
        let can_read = self.can_read(queried).await?;
        let reader = Reader {
            req: self.req,
            paths: &self.paths,
            entity: queried.entity(),
            resolved_field: field,
            show_hidden_fields: self.show_hidden_fields,
        };
        let fields = queried.fields();
        if !reader.finds(fields, &segments, false, &mut HashMap::new())
            || !reader
                .reads(fields, &segments, false, can_read, &mut Vec::new())
                .await?
        {
            self.errors.push(field_path);
        }
        Ok(())
    }
}

fn is_met_by_no_id(operator: Operator, value: &Value, id_type: IdType) -> bool {
    let is_number = id_type == IdType::Number;
    let is_none = value.is_null() || is_number && value.is_string() && to_number(value).is_nan();
    match operator {
        Operator::Exists => value.as_bool() != Some(true) && value.as_str() != Some("true"),
        Operator::Equals => is_none,
        Operator::NotEquals => !is_none,
        Operator::Like => is_number && is_none,
        Operator::NotLike => is_number && !is_none,
        Operator::In => match value {
            Value::Array(values) => values.iter().any(Value::is_null),
            value => value.is_null(),
        },
        Operator::NotIn => value.is_null() || value.as_array().is_some_and(Vec::is_empty),
        _ => false,
    }
}

fn restrict_related(
    paths: &[QueryPath<'_>],
    mut accesses: Vec<Option<Where>>,
    operator: Operator,
    value: Value,
    fits_none: bool,
) -> Where {
    let mut tail = String::new();
    let mut scoped: Option<Where> = None;
    for (index, path) in paths.iter().enumerate().rev() {
        let access = accesses.get_mut(index + 1).and_then(Option::take);
        scoped = match (scoped, access) {
            (None, None) => {
                tail = if tail.is_empty() {
                    path.path.clone()
                } else {
                    joined(&path.path, &tail)
                };
                None
            }
            (inner, access) => {
                let mut inner =
                    inner.unwrap_or_else(|| field(tail.as_str()).is(operator, value.clone()));
                let mut without = None;
                if let Some(access) = access {
                    if fits_none && index + 2 == paths.len() {
                        let readable = Value::from(access.clone());
                        without = Some(field(&path.path).is(Operator::NotEquals, readable));
                    }
                    inner = inner.and(access);
                }
                let found = if path.field.as_deref().is_some_and(is_many) {
                    field(&path.path).contains(inner)
                } else {
                    prefix_paths(inner, &path.path)
                };
                Some(match without {
                    Some(without) => found.or(without),
                    None => found,
                })
            }
        };
    }
    scoped.unwrap_or_else(|| field(tail).is(operator, value))
}

struct Reader<'r, 'a> {
    req: &'a Req,
    paths: &'r Paths<'a>,
    entity: EntityConfig,
    resolved_field: &'r FlattenedField,
    show_hidden_fields: bool,
}

type Found = HashMap<(usize, usize, bool), bool>;

fn takes_any_path(field: &FlattenedField) -> bool {
    matches!(field.kind, FieldKind::Json(_) | FieldKind::RichText(_))
}

impl<'a> Reader<'_, 'a> {
    fn skip_locale<'s>(
        &self,
        field: &FlattenedField,
        parent_is_localized: bool,
        rest: &'s [&'s str],
    ) -> &'s [&'s str] {
        let (Some(localization), [next, after @ ..]) = (&self.paths.config.localization, rest)
        else {
            return rest;
        };
        let is_localized = field.localized && !parent_is_localized;
        if is_localized && (localization.locale(next).is_some() || self.paths.locale == Some(next))
        {
            after
        } else {
            rest
        }
    }

    fn finds(
        &self,
        fields: &'a [FlattenedField],
        segments: &[&str],
        parent_is_localized: bool,
        known: &mut Found,
    ) -> bool {
        let Some((name, rest)) = segments.split_first() else {
            return false;
        };
        let Some(field) = fields.iter().find(|field| field.name() == Some(name)) else {
            return false;
        };
        let key = (
            fields.as_ptr() as usize,
            segments.len(),
            parent_is_localized,
        );
        if let Some(is_found) = known.get(&key) {
            return *is_found;
        }
        let rest = self.skip_locale(field, parent_is_localized, rest);
        let is_localized = parent_is_localized || field.localized;
        let is_found = rest.is_empty()
            || takes_any_path(field)
            || match &field.kind {
                FieldKind::Blocks(_) => {
                    rest == ["blockType"]
                        || field
                            .blocks
                            .iter()
                            .filter_map(|block| block.resolve(self.paths.config))
                            .any(|block| {
                                self.finds(&block.flattened_fields, rest, is_localized, known)
                            })
                }
                FieldKind::Relationship(_) | FieldKind::Upload(_) => true,
                _ => self.finds(&field.fields, rest, is_localized, known),
            };
        known.insert(key, is_found);
        is_found
    }

    fn has_same_shape(&self, field: &FlattenedField) -> bool {
        let resolved = self.resolved_field;
        resolved.relation_to().is_none()
            || (field.relation_to() == resolved.relation_to()
                && field.has_many() == resolved.has_many())
    }

    fn reads<'b>(
        &'b self,
        fields: &'a [FlattenedField],
        segments: &'b [&'b str],
        parent_is_localized: bool,
        is_inherited: bool,
        open_blocks: &'b mut Vec<usize>,
    ) -> BoxFuture<'b, Result<bool>> {
        Box::pin(async move {
            let Some((name, rest)) = segments.split_first() else {
                return Ok(false);
            };
            let Some(field) = fields.iter().find(|field| field.name() == Some(name)) else {
                return Ok(false);
            };
            if field.hidden && !self.show_hidden_fields {
                return Ok(false);
            }
            let is_allowed = match &field.access.read {
                Some(access) => access.call(self.access_args()).await?,
                None => is_inherited,
            };
            if !is_allowed {
                return Ok(false);
            }
            let rest = self.skip_locale(field, parent_is_localized, rest);
            let is_localized = parent_is_localized || field.localized;
            if rest.is_empty() {
                return Ok(self.has_same_shape(field));
            }
            if takes_any_path(field) {
                return Ok(true);
            }
            match &field.kind {
                FieldKind::Blocks(_) => {
                    if rest == ["blockType"] {
                        return Ok(true);
                    }
                    for block in &field.blocks {
                        let Some(block) = block.resolve(self.paths.config) else {
                            continue;
                        };
                        let fields = &block.flattened_fields;
                        if !self.finds(fields, rest, is_localized, &mut HashMap::new()) {
                            continue;
                        }
                        let id = Arc::as_ptr(block) as usize;
                        if open_blocks.contains(&id) {
                            return Ok(false);
                        }
                        open_blocks.push(id);
                        let can_read = self
                            .reads(fields, rest, is_localized, true, open_blocks)
                            .await?;
                        open_blocks.pop();
                        if !can_read {
                            return Ok(false);
                        }
                    }
                    Ok(true)
                }
                FieldKind::Relationship(_) | FieldKind::Upload(_) => Ok(self.has_same_shape(field)),
                _ => {
                    self.reads(&field.fields, rest, is_localized, true, open_blocks)
                        .await
                }
            }
        })
    }

    fn access_args(&self) -> FieldAccessArgs {
        FieldAccessArgs {
            req: self.req.clone(),
            entity: self.entity.clone(),
            id: None,
            data: None,
            doc: None,
            sibling_data: None,
            block_data: None,
        }
    }
}
