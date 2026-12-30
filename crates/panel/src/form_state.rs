mod editor;

use std::sync::Arc;

use cargohold_contracts::{
    Access, AllOr, Block, BlockRef, BlocksFilter, BoxFuture, Component, ConditionArgs,
    DefaultValue, DefaultValueArgs, Document, DocumentRef, EntityConfig, Error, Field,
    FieldAccessArgs, FieldKind, FieldOperation, FieldPermissions, FieldState, FieldsPermissions,
    FilterOption, FilterOptions, FilterOptionsArgs, FormState, Id, Label, Node, PathSegment,
    RelationshipField, Req, Result, Row, SanitizedConfig, Select, SelectFilterOptionsArgs,
    SelectMode, TabField, Toggle, UploadField, ValidateArgs, ValidateEvent, Validity, Value,
    document, field, json,
};
use cargohold_fields::{js::is_truthy, validate};
use cargohold_hooks::join_all;
use cargohold_query::{block_select, is_selected};

use crate::{
    client_config::{Client, JoinTargets, join_targets},
    component::{self, Props, ui},
    schema::Paths,
};

const HIERARCHY_TYPES: &str = "@payloadcms/ui#HierarchyTypeField";

pub(crate) struct Build<'a> {
    pub(crate) req: &'a Req,
    pub(crate) entity: Option<EntityConfig>,
    pub(crate) id: Option<Id>,
    pub(crate) operation: FieldOperation,
    pub(crate) document: Option<Document>,
    pub(crate) field_paths: Option<Paths>,
    pub(crate) block: Option<Document>,
    pub(crate) permissions: Option<AllOr<FieldsPermissions>>,
    pub(crate) preferences: Document,
    pub(crate) previous: FormState,
    pub(crate) read_only: bool,
    pub(crate) render_all: bool,
    pub(crate) schema_path: String,
    pub(crate) select: Option<Select>,
    pub(crate) skip_validation: bool,
}

impl<'a> Build<'a> {
    pub(crate) fn new(req: &'a Req, schema_path: impl Into<String>) -> Self {
        Self {
            req,
            entity: None,
            id: None,
            operation: FieldOperation::Update,
            document: None,
            field_paths: None,
            block: None,
            permissions: None,
            preferences: Document::new(),
            previous: FormState::new(),
            read_only: false,
            render_all: false,
            schema_path: schema_path.into(),
            select: None,
            skip_validation: false,
        }
    }

    pub(crate) async fn run(mut self, fields: &[Field], mut data: Document) -> Result<FormState> {
        let mode = self
            .select
            .as_ref()
            .map_or(SelectMode::Include, Select::mode);
        fill(
            Fill {
                req: self.req,
                mode,
                select: self.select.as_ref(),
            },
            fields,
            &mut data,
        )
        .await?;
        let data = Arc::new(data);
        let full = match self.document.take() {
            Some(document) => Arc::new(document),
            None => data.clone(),
        };
        let level = Level {
            paths: Paths::root(&self.schema_path),
            place: Vec::new(),
            block: self.block.take().map(DocumentRef::from),
            permissions: self.permissions.as_ref(),
            select: self.select.clone(),
            mode,
            is_shown: true,
        };
        let preferences = Arc::new(std::mem::take(&mut self.preferences));
        let joins = match &self.entity {
            Some(EntityConfig::Collection(collection)) => join_targets(collection),
            _ => Vec::new(),
        };
        let walk = Walk {
            client: Client::of(self.req),
            joins,
            build: &self,
            data,
            full,
            preferences,
        };
        Ok(walk.fields(fields, level).await?.state)
    }
}

#[derive(Clone, Copy)]
struct Fill<'a> {
    req: &'a Req,
    mode: SelectMode,
    select: Option<&'a Select>,
}

fn nested(select: Option<&Select>, name: &str) -> Option<Select> {
    match select?.0.get(name) {
        Some(Value::Object(select)) => Some(Select(select.clone())),
        _ => None,
    }
}

fn block_of<'a>(
    config: &'a SanitizedConfig,
    blocks: &'a [BlockRef],
    slug: &str,
) -> Option<&'a Block> {
    if let Some(block) = config.block(slug) {
        return Some(&block.block);
    }
    blocks.iter().find_map(|block| match block {
        BlockRef::Block(block) if block.slug == slug => Some(&**block),
        _ => None,
    })
}

async fn default_value(req: &Req, field: &Field) -> Option<Value> {
    let result = match field.default_value.as_ref()? {
        DefaultValue::Value(value) => return Some(value.clone()),
        DefaultValue::Function(function) => {
            function.call(DefaultValueArgs { req: req.clone() }).await
        }
    };
    result.unwrap_or_else(|error| {
        let name = field.name().unwrap_or_default();
        tracing::error!("Error calculating default value for field: {name}: {error}");
        None
    })
}

fn fill<'a>(
    at: Fill<'a>,
    fields: &'a [Field],
    data: &'a mut Document,
) -> BoxFuture<'a, Result<()>> {
    Box::pin(async move {
        for field in fields {
            let name = field.name().filter(|_| field.affects_data());
            if let Some(name) = name {
                if !is_selected(at.select, at.mode, name) {
                    data.shift_remove(name);
                    continue;
                }
                if !data.contains_key(name)
                    && let Some(value) = default_value(at.req, field).await
                {
                    data.insert(name.into(), value);
                }
            }
            let own_select = name.and_then(|name| nested(at.select, name));
            let inside = Fill {
                select: if name.is_some() {
                    own_select.as_ref()
                } else {
                    at.select
                },
                ..at
            };
            match (&field.kind, name) {
                (FieldKind::Array(kind), Some(name)) => {
                    let rows = data.get_mut(name).and_then(Value::as_array_mut);
                    for row in rows.into_iter().flatten().filter_map(Value::as_object_mut) {
                        fill(inside, &kind.fields, row).await?;
                        fill_id(at.req, &kind.fields, row).await;
                    }
                }
                (FieldKind::Blocks(kind), Some(name)) => {
                    let select = at.select.and_then(|select| select.0.get(name));
                    let rows = data.get_mut(name).and_then(Value::as_array_mut);
                    for row in rows.into_iter().flatten().filter_map(Value::as_object_mut) {
                        let slug = row.get("blockType").and_then(Value::as_str);
                        let config = &at.req.cms.config;
                        let block = slug.and_then(|slug| block_of(config, &kind.blocks, slug));
                        let Some(block) = block else { continue };
                        let (select, mode) = block_select(select, at.mode, &block.slug);
                        let select = as_select(select);
                        let inside = Fill {
                            req: at.req,
                            mode,
                            select: select.as_ref(),
                        };
                        fill(inside, &block.fields, row).await?;
                        fill_id(at.req, &block.fields, row).await;
                    }
                }
                (FieldKind::Group(_) | FieldKind::Tab(_), Some(name)) => {
                    let group = data.entry(name).or_insert(Value::Null);
                    if !group.is_object() {
                        *group = Document::new().into();
                    }
                    if let Value::Object(group) = group {
                        fill(inside, field.fields(), group).await?;
                    }
                }
                (FieldKind::Group(_) | FieldKind::Tab(_), None)
                | (FieldKind::Collapsible(_) | FieldKind::Row(_) | FieldKind::Tabs(_), _) => {
                    fill(at, field.fields(), data).await?;
                }
                _ => {}
            }
        }
        Ok(())
    })
}

fn as_select(select: Option<Value>) -> Option<Select> {
    match select {
        Some(Value::Object(select)) => Some(Select(select)),
        _ => None,
    }
}

async fn fill_id(req: &Req, fields: &[Field], row: &mut Document) {
    if is_truthy(row.get("id")) {
        return;
    }
    let field = fields.iter().find(|field| field.name() == Some("id"));
    if let Some(field) = field
        && let Some(id) = default_value(req, field).await
    {
        row.insert("id".into(), id);
    }
}

#[derive(Clone)]
struct Level<'a> {
    paths: Paths,
    place: Vec<PathSegment>,
    block: Option<DocumentRef>,
    permissions: Option<&'a AllOr<FieldsPermissions>>,
    select: Option<Select>,
    mode: SelectMode,
    is_shown: bool,
}

#[derive(Default)]
struct Output {
    state: FormState,
    errors: Vec<String>,
}

impl Output {
    fn add(&mut self, other: Self) {
        self.state.extend(other.state);
        self.errors.extend(other.errors);
    }
}

#[derive(Clone, Copy)]
enum Allowed<'a> {
    All,
    No,
    Some(&'a FieldPermissions),
}

struct Walk<'a> {
    client: Client<'a>,
    joins: JoinTargets,
    build: &'a Build<'a>,
    data: Arc<Document>,
    full: Arc<Document>,
    preferences: Arc<Document>,
}

pub(crate) fn is_hidden_or_disabled(field: &Field) -> bool {
    let is_disabled = match &field.admin.disabled {
        Toggle::Enabled(places) => *places == Default::default() || places.field == Some(true),
        _ => false,
    };
    field.hidden || is_disabled
}

fn segments(path: &str) -> Vec<PathSegment> {
    let parts = path.split('.').filter(|part| !part.is_empty());
    parts
        .map(|part| match part.parse() {
            Ok(index) => PathSegment::Index(index),
            Err(_) => part.into(),
        })
        .collect()
}

fn fields_of(permissions: Allowed<'_>) -> Option<&AllOr<FieldsPermissions>> {
    match permissions {
        Allowed::All => Some(&AllOr::All),
        Allowed::No => None,
        Allowed::Some(permissions) => permissions.fields.as_ref(),
    }
}

fn related_id(value: &Value) -> Option<Value> {
    match value {
        Value::Object(doc) => doc.get("id").cloned(),
        value => Some(value.clone()),
    }
}

fn polymorphic(value: &Value) -> Value {
    let mut relation = Document::new();
    if let Some(relation_to) = value.get("relationTo") {
        relation.insert("relationTo".into(), relation_to.clone());
    }
    if let Some(id) = value.get("value").and_then(related_id) {
        relation.insert("value".into(), id);
    }
    relation.into()
}

impl<'a> Walk<'a> {
    fn sibling(&self, place: &[PathSegment]) -> DocumentRef {
        DocumentRef::at_path(self.data.clone(), place.iter().cloned())
    }

    fn fields<'b>(
        &'b self,
        fields: &'b [Field],
        level: Level<'b>,
    ) -> BoxFuture<'b, Result<Output>> {
        Box::pin(async move {
            let level = &level;
            let work = fields.iter().enumerate();
            let work = work.map(|(index, field)| -> BoxFuture<'_, Result<Output>> {
                Box::pin(self.field(field, index, level))
            });
            let mut output = Output::default();
            for field in join_all(work).await? {
                output.add(field);
            }
            Ok(output)
        })
    }

    fn passes_condition(&self, field: &Field, paths: &Paths, level: &Level<'_>) -> bool {
        let is_met = field.admin.condition.as_ref().is_none_or(|condition| {
            condition.call(ConditionArgs {
                data: self.full.clone(),
                sibling_data: self.sibling(&level.place),
                block_data: level.block.clone(),
                operation: self.build.operation,
                path: segments(&paths.path),
                user: self.build.req.user.clone(),
            })
        });
        is_met && level.is_shown
    }

    async fn field(&self, field: &Field, index: usize, level: &Level<'_>) -> Result<Output> {
        let own_paths = self.build.field_paths.as_ref();
        let paths = match own_paths.filter(|_| level.paths.path.is_empty()) {
            Some(paths) => paths.clone(),
            None => level.paths.of(field, index),
        };
        let name = field.name().filter(|_| field.affects_data());
        if let Some(name) = name
            && paths.path != "id"
            && !is_selected(level.select.as_ref(), level.mode, name)
        {
            return Ok(Output::default());
        }
        let build = self.build;
        let is_shown = self.passes_condition(field, &paths, level);
        let previous = build.previous.get(&paths.path);
        let is_added = !build.render_all && previous.is_none();
        let mut state = FieldState::new();
        state.last_rendered_path =
            previous.and_then(|previous| previous.last_rendered_path.clone());
        state.added_by_server = is_added.then_some(true);
        state.passes_condition = (!is_shown).then_some(false);

        let siblings = self.sibling(&level.place);
        let is_container = name.is_none()
            && matches!(
                field.kind,
                FieldKind::Collapsible(_) | FieldKind::Group(_) | FieldKind::Row(_)
            );
        let mut output = Output::default();
        let mut permissions = Allowed::All;
        match (&field.kind, name) {
            (FieldKind::Tab(kind), _) => {
                return self.tab(kind, field, paths, level, is_shown).await;
            }
            _ if !is_shown && !is_container => {
                let value = name.and_then(|name| siblings.get(name));
                state.value = value.cloned();
                state.initial_value = value.cloned();
                output.state.insert(paths.path, state);
                return Ok(output);
            }
            (_, Some(name)) => {
                if is_hidden_or_disabled(field) {
                    return Ok(output);
                }
                permissions = match level.permissions {
                    Some(AllOr::All) => Allowed::All,
                    Some(AllOr::Some(fields)) => match fields.get(name) {
                        Some(AllOr::All) => Allowed::All,
                        Some(AllOr::Some(permissions)) => Allowed::Some(permissions),
                        None => Allowed::No,
                    },
                    None => Allowed::No,
                };
                let own = Own {
                    field,
                    name,
                    paths: &paths,
                    level,
                    siblings: &siblings,
                    value: siblings.get(name),
                    permissions,
                };
                let Some(own) = self.data_field(own, state).await? else {
                    return Ok(output);
                };
                output = own;
            }
            (FieldKind::Ui(_), None) => {
                state.disable_form_data = Some(true);
                output.state.insert(paths.path.clone(), state);
            }
            _ => {
                let is_tabs = matches!(field.kind, FieldKind::Tabs(_));
                let mut state = FieldState::new().disable_form_data(true);
                if is_tabs {
                    let saved = self.saved(&paths.path);
                    let saved = |name| saved?.get(name).filter(|value| !value.is_null());
                    state.active_tab = previous
                        .and_then(|previous| previous.active_tab.clone())
                        .or_else(|| saved("activeTab").or_else(|| saved("tabIndex")).cloned());
                } else {
                    state.passes_condition = (!is_shown).then_some(false);
                    state.added_by_server = is_added.then_some(true);
                }
                output.state.insert(paths.path.clone(), state);
                let inside = Level {
                    paths: paths.clone(),
                    is_shown,
                    ..level.clone()
                };
                output.add(self.fields(field.fields(), inside).await?);
                if is_tabs {
                    return Ok(output);
                }
            }
        }
        if let Some(state) = output.state.get_mut(&paths.path)
            && !is_hidden_or_disabled(field)
        {
            let nodes = match &field.kind {
                FieldKind::RichText(kind)
                    if self.needs_render(&state.last_rendered_path, &paths.path) =>
                {
                    let value = name.and_then(|name| siblings.get(name));
                    let read_only =
                        self.is_read_only(permissions) || field.admin.read_only == Some(true);
                    match &kind.editor {
                        Some(editor) => {
                            self.editor_state(
                                editor,
                                name.unwrap_or_default(),
                                &paths.schema,
                                value,
                                read_only,
                            )
                            .await?
                        }
                        None => Props::new(),
                    }
                }
                _ => Props::new(),
            };
            self.render(field, &paths, level, permissions, nodes, state);
        }
        Ok(output)
    }

    fn saved(&self, path: &str) -> Option<&Value> {
        self.preferences.get("fields")?.get(path)
    }

    async fn tab(
        &self,
        kind: &TabField,
        field: &Field,
        paths: Paths,
        level: &Level<'_>,
        is_shown: bool,
    ) -> Result<Output> {
        let mut output = Output::default();
        if let Some(id) = &kind.id {
            let mut state = FieldState::new().passes_condition(is_shown);
            if !self.build.render_all && !self.build.previous.contains_key(id) {
                state.added_by_server = Some(true);
            }
            output.state.insert(id.clone(), state);
        }
        if !is_shown {
            return Ok(output);
        }
        let mut inside = Level {
            paths,
            ..level.clone()
        };
        if let Some(name) = field.name() {
            inside.permissions = match level.permissions {
                Some(AllOr::All) => Some(&AllOr::All),
                Some(AllOr::Some(fields)) => match fields.get(name) {
                    Some(AllOr::All) => Some(&AllOr::All),
                    Some(AllOr::Some(permissions)) => permissions.fields.as_ref(),
                    None => None,
                },
                None => None,
            };
            inside.select = nested(level.select.as_ref(), name);
            inside.place.push(name.into());
        }
        output.add(self.fields(&kind.fields, inside).await?);
        Ok(output)
    }

    async fn validate(&self, own: &Own<'_>) -> Option<String> {
        if self.build.skip_validation {
            return None;
        }
        let path = &own.paths.path;
        let previous = self.build.previous.get(path);
        let result = validate(ValidateArgs {
            value: own.value.cloned(),
            req: self.build.req.clone(),
            field: own.field.clone(),
            entity: self.build.entity.clone(),
            id: self.build.id.clone(),
            operation: Some(self.build.operation),
            event: Some(ValidateEvent::Change),
            override_access: false,
            path: segments(path),
            previous_value: previous.and_then(|previous| previous.initial_value.clone()),
            preferences: Some(self.preferences.clone()),
            data: self.full.clone(),
            sibling_data: own.siblings.clone(),
            block_data: own.level.block.clone(),
        });
        match result.await {
            Ok(Validity::Valid) => None,
            Ok(Validity::Invalid(message)) => Some(message),
            Err(error) => {
                let message = format!("Error validating field at path: {path}");
                tracing::error!("{message}: {error}");
                Some(message)
            }
        }
    }

    async fn data_field(&self, own: Own<'_>, mut state: FieldState) -> Result<Option<Output>> {
        let build = self.build;
        if let (Some(read), Some(entity)) = (&own.field.access.read, &build.entity) {
            let is_readable = read
                .call(FieldAccessArgs {
                    req: build.req.clone(),
                    entity: entity.clone(),
                    id: build.id.clone(),
                    data: Some(self.full.clone()),
                    doc: None,
                    sibling_data: Some(own.siblings.clone()),
                    block_data: own.level.block.clone(),
                })
                .await?;
            if !is_readable {
                return Ok(None);
            }
        }
        let path = &own.paths.path;
        let mut output = Output::default();
        if let Some(message) = self.validate(&own).await {
            state.error_message = Some(message);
            output.errors.push(path.clone());
        }
        let count = |rows: &[Value]| match own.value {
            Some(Value::Null) => Value::Null,
            _ => rows.len().into(),
        };
        let rows = own.value.and_then(Value::as_array);
        let rows = rows.map(Vec::as_slice).unwrap_or_default();
        let mut own_errors = None;
        let mut value = own.value.cloned();
        match &own.field.kind {
            FieldKind::Array(kind) => {
                value = Some(count(rows));
                let permissions = fields_of(own.permissions);
                let mut states = Vec::new();
                for (index, row) in rows.iter().enumerate() {
                    let paths = own.paths.row(index, None);
                    let id = row.get("id").cloned().unwrap_or_default();
                    let id_state = FieldState::new().value(id.clone()).initial_value(id);
                    output.state.insert(format!("{}.id", paths.path), id_state);
                    let inside = Level {
                        paths,
                        place: own.place(index),
                        block: own.level.block.clone(),
                        permissions,
                        select: nested(own.level.select.as_ref(), own.name),
                        mode: own.level.mode,
                        is_shown: true,
                    };
                    let inside = self.fields(&kind.fields, inside).await?;
                    output.add(inside);
                    states.push(self.row(own.field, path, row));
                }
                state.rows = Some(states);
            }
            FieldKind::Blocks(kind) => {
                value = Some(count(rows));
                let allowed = match &kind.filter_options {
                    None => None,
                    Some(BlocksFilter::Slugs(slugs)) => Some(slugs.clone()),
                    Some(BlocksFilter::Function(function)) => {
                        function.call(self.filter_args(&own, None)).await?
                    }
                };
                let mut has_invalid = false;
                let mut states = Vec::new();
                for (index, row) in rows.iter().enumerate() {
                    let slug = row.get("blockType").and_then(Value::as_str);
                    let slug = slug.unwrap_or("undefined");
                    let config = &build.req.cms.config;
                    let Some(block) = block_of(config, &kind.blocks, slug) else {
                        return Err(Error::internal(format!(
                            "Block with type \"{slug}\" was found in block data, but no block with that type is defined in the config for field with schema path {}.",
                            own.paths.schema
                        )));
                    };
                    let paths = own.paths.row(index, Some(slug));
                    let row_state = self.row(own.field, path, row).block_type(slug);
                    let is_new = row_state.added_by_server;
                    let mut id_state = FieldState::new();
                    let id = row.get("id").cloned().unwrap_or_default();
                    id_state.value = Some(id.clone());
                    id_state.initial_value = Some(id);
                    id_state.added_by_server = is_new;
                    let id_path = format!("{}.id", paths.path);
                    if allowed
                        .as_ref()
                        .is_some_and(|allowed| !allowed.iter().any(|one| one == slug))
                    {
                        let vars = document! { "block": slug };
                        let message = build.req.t_with("validation:invalidBlock", &vars);
                        id_state.error_message = Some(message);
                        id_state.valid = Some(false);
                        output.errors.push(id_path.clone());
                        has_invalid = true;
                    }
                    output.state.insert(id_path, id_state);
                    let mut type_state = FieldState::new().value(slug).initial_value(slug);
                    type_state.added_by_server = is_new;
                    output
                        .state
                        .insert(format!("{}.blockType", paths.path), type_state);
                    let mut name_state = FieldState::new();
                    name_state.added_by_server = is_new;
                    let name = row.get("blockName").filter(|name| is_truthy(Some(name)));
                    name_state.value = name.cloned();
                    name_state.initial_value = name.cloned();
                    output
                        .state
                        .insert(format!("{}.blockName", paths.path), name_state);

                    let permissions = match own.permissions {
                        Allowed::All => Some(&AllOr::All),
                        Allowed::No => None,
                        Allowed::Some(permissions) => match &permissions.blocks {
                            Some(AllOr::All) => Some(&AllOr::All),
                            Some(AllOr::Some(blocks)) => match blocks.get(slug) {
                                Some(AllOr::All) => Some(&AllOr::All),
                                Some(AllOr::Some(block)) => block.fields.as_ref(),
                                None => None,
                            },
                            None => None,
                        },
                    };
                    let select = own.level.select.as_ref();
                    let select = select.and_then(|select| select.0.get(own.name));
                    let (select, mode) = block_select(select, own.level.mode, slug);
                    let place = own.place(index);
                    let inside = Level {
                        paths,
                        block: Some(self.sibling(&place)),
                        place,
                        permissions,
                        select: as_select(select),
                        mode,
                        is_shown: true,
                    };
                    output.add(self.fields(&block.fields, inside).await?);
                    states.push(row_state);
                }
                if has_invalid {
                    let errors = output.errors.iter().filter(|error| *error != path);
                    own_errors = Some(errors.cloned().collect());
                }
                state.blocks_filter_options = allowed;
                state.rows = Some(states);
            }
            FieldKind::Group(kind) => {
                value = None;
                state.disable_form_data = Some(true);
                let mut place = own.level.place.clone();
                place.push(own.name.into());
                let inside = Level {
                    paths: own.paths.clone(),
                    place,
                    permissions: fields_of(own.permissions),
                    select: nested(own.level.select.as_ref(), own.name),
                    is_shown: true,
                    ..own.level.clone()
                };
                output.add(self.fields(&kind.fields, inside).await?);
            }
            FieldKind::Relationship(RelationshipField { filter_options, .. })
            | FieldKind::Upload(UploadField { filter_options, .. }) => {
                let relation = own
                    .field
                    .relation_to()
                    .ok_or_else(|| Error::internal("no relation"))?;
                if let Some(filter) = filter_options {
                    let mut filters = indexmap::IndexMap::new();
                    for collection in relation.collections() {
                        let filter = match filter {
                            FilterOptions::Where(filter) => FilterOption::Where(filter.clone()),
                            FilterOptions::Function(function) => {
                                let args = self.filter_args(&own, Some(collection.clone()));
                                match function.call(args).await? {
                                    Access::Allow => FilterOption::Where(Default::default()),
                                    Access::Deny => FilterOption::Where(field("id").exists(false)),
                                    Access::Where(filter) => FilterOption::Where(filter),
                                }
                            }
                        };
                        filters.insert(collection.clone(), filter);
                    }
                    state.filter_options = Some(filters);
                }
                let is_polymorphic = relation.is_polymorphic();
                value = match own.value {
                    Some(Value::Array(values)) if own.field.has_many() => {
                        let values = values.iter().map(|value| match value {
                            value if is_polymorphic => polymorphic(value),
                            value => related_id(value).unwrap_or_default(),
                        });
                        Some(values.collect())
                    }
                    _ if own.field.has_many() => None,
                    Some(value) if is_polymorphic => {
                        let is_relation =
                            value.get("relationTo").is_some() && value.get("value").is_some();
                        is_relation.then(|| polymorphic(value))
                    }
                    Some(Value::Object(doc)) if !doc.contains_key("id") => own.value.cloned(),
                    Some(value) => related_id(value),
                    None => None,
                };
            }
            FieldKind::Select(kind) => {
                if let Some(filter) = &kind.filter_options {
                    let options = filter
                        .call(SelectFilterOptionsArgs {
                            req: build.req.clone(),
                            options: kind.options.clone(),
                            data: self.full.clone(),
                            sibling_data: own.siblings.clone(),
                        })
                        .await?;
                    let options = self.client.options(&options);
                    state.select_filter_options = options.as_array().cloned();
                }
            }
            _ => {}
        }
        let mut errors: Vec<String> = Vec::new();
        for error in own_errors.as_ref().unwrap_or(&output.errors) {
            if !errors.contains(error) {
                errors.push(error.clone());
            }
        }
        if !output.errors.is_empty() {
            state.valid = Some(false);
            state.error_paths = Some(errors);
        }
        state.value.clone_from(&value);
        state.initial_value = value;
        output.state.insert(path.clone(), state);
        Ok(Some(output))
    }

    fn filter_args(&self, own: &Own<'_>, relation_to: Option<String>) -> FilterOptionsArgs {
        FilterOptionsArgs {
            req: self.build.req.clone(),
            id: self.build.id.clone(),
            relation_to,
            data: self.full.clone(),
            sibling_data: own.siblings.clone(),
            block_data: own.level.block.clone(),
        }
    }

    fn row(&self, field: &Field, path: &str, row: &Value) -> Row {
        let id = match row.get("id") {
            Some(Value::String(id)) => id.clone(),
            Some(id) => id.to_string(),
            None => String::new(),
        };
        let previous = self.build.previous.get(path);
        let previous = previous.and_then(|previous| previous.rows.as_ref());
        let previous = previous.and_then(|rows| rows.iter().find(|row| row.id == id));
        let saved = self.saved(path).and_then(|saved| saved.get("collapsed"));
        let is_collapsed = match (previous.and_then(|previous| previous.collapsed), saved) {
            (Some(is_collapsed), _) => is_collapsed,
            (None, Some(Value::Array(saved))) => saved.iter().any(|saved| *saved == id.as_str()),
            _ => field.admin.init_collapsed == Some(true),
        };
        let mut row = Row::new(id).is_loading(false);
        row.last_rendered_path = previous.and_then(|previous| previous.last_rendered_path.clone());
        row.added_by_server = previous.is_none().then_some(true);
        row.collapsed = is_collapsed.then_some(true);
        row
    }

    fn needs_render(&self, last: &Option<String>, path: &str) -> bool {
        self.build.render_all || last.as_deref().filter(|last| !last.is_empty()) != Some(path)
    }

    fn is_read_only(&self, permissions: Allowed<'_>) -> bool {
        match permissions {
            _ if self.build.read_only => true,
            Allowed::All => false,
            Allowed::No => true,
            Allowed::Some(permissions) => !match self.build.operation {
                FieldOperation::Create => permissions.create,
                FieldOperation::Read => permissions.read,
                FieldOperation::Update => permissions.update,
                FieldOperation::Validate => permissions.validate,
            },
        }
    }

    fn render(
        &self,
        field: &Field,
        paths: &Paths,
        level: &Level<'_>,
        permissions: Allowed<'_>,
        nodes: Props,
        state: &mut FieldState,
    ) {
        let is_needed = self.needs_render(&state.last_rendered_path, &paths.path);
        let blocks = match &field.kind {
            FieldKind::Array(_) => None,
            FieldKind::Blocks(kind) => Some(&kind.blocks),
            _ if !is_needed => return,
            _ => None,
        };
        let mut client_props = None;
        let mut element = |component: &Component, key: String| {
            let props =
                client_props.get_or_insert_with(|| self.props(field, paths, level, permissions));
            let mut element = component::element(component, props);
            if let Some(element) = &mut element {
                element.key = Some(key);
                if element.component == HIERARCHY_TYPES
                    && let FieldKind::Select(kind) = &field.kind
                {
                    let options = self.client.options(&kind.options);
                    element.props.insert("options".into(), options.into());
                }
            }
            element
        };
        let key = |name: &str| format!("field.admin.components.{name}");
        let config = &self.build.req.cms.config;
        let i18n = &self.build.req.i18n;
        for (index, row) in state.rows.iter_mut().flatten().enumerate() {
            let path = format!("{}.{index}", paths.path);
            if !self.needs_render(&row.last_rendered_path, &path) {
                continue;
            }
            row.last_rendered_path = Some(path);
            let block_type = row.block_type.as_deref();
            let (label, labels) = match (&field.kind, blocks) {
                (FieldKind::Array(kind), _) => (
                    field.admin.components.row_label.as_ref(),
                    kind.labels.as_ref(),
                ),
                (_, blocks) => {
                    let blocks = blocks.map(Vec::as_slice).unwrap_or_default();
                    let block = block_type.and_then(|slug| block_of(config, blocks, slug));
                    let admin = block.and_then(|block| block.admin.as_ref());
                    let label = admin.and_then(|admin| admin.components.get("Label"));
                    (label, block.and_then(|block| block.labels.as_ref()))
                }
            };
            if let Some(mut label) = label.and_then(|label| element(label, index.to_string())) {
                let number = index + 1;
                let singular = labels.and_then(|labels| labels.singular.resolve(i18n));
                let text = format!("{} {number:02}", singular.unwrap_or_default());
                label.props.insert("rowLabel".into(), text.into());
                label.props.insert("rowNumber".into(), number.into());
                if let Some(block_type) = block_type {
                    label.props.insert("blockType".into(), block_type.into());
                }
                row.custom_components
                    .insert("RowLabel".into(), label.into());
            }
        }
        if !is_needed {
            return;
        }
        state.last_rendered_path = Some(paths.path.clone());

        let watch = |node: Node| {
            let watch = ui("WatchCondition").prop("path", paths.path.as_str());
            Node::from(watch.prop("children", node))
        };
        let own = &field.admin.components;
        let mut custom = Props::new();
        let mut add = |name: &str, node: Node| {
            custom.insert(name.into(), node);
        };
        if let FieldKind::RichText(kind) = &field.kind
            && let Some(editor) = &kind.editor
        {
            let field = element(&editor.components().field, key("Field"));
            let field = field.map(|mut field| {
                field.props.extend(self.editor_props(editor, &paths.schema));
                field.prop("initialLexicalFormState", Node::object(nodes))
            });
            add("Field", watch(field.map_or_else(Node::default, Node::from)));
        }
        let mut render = |component: &Component, key: String| {
            element(component, key).map_or_else(Node::default, Node::from)
        };
        if matches!(field.kind, FieldKind::Ui(_)) {
            for (name, component) in &own.other {
                add(name, render(component, key(name)));
            }
        }
        if let Some(Label::Function(_)) = &field.admin.description {
            let description = field.admin.description.as_ref();
            let description = description.and_then(|text| text.resolve(&self.build.req.i18n));
            let element = ui("FieldDescription").prop("path", paths.path.as_str());
            let element = element.prop("description", description.unwrap_or_default());
            add("Description", element.into());
        }
        let mut list = |components: &[Component]| -> Node {
            let components = components.iter().enumerate();
            components
                .map(|(index, component)| render(component, index.to_string()))
                .collect()
        };
        if !own.after_input.is_empty() {
            add("AfterInput", list(&own.after_input));
        }
        if !own.before_input.is_empty() {
            add("BeforeInput", list(&own.before_input));
        }
        let named = [
            ("Description", &own.description),
            ("Error", &own.error),
            ("Label", &own.label),
        ];
        for (name, component) in named {
            if let Some(component) = component {
                add(name, render(component, key(name)));
            }
        }
        if let Some(component) = &own.field {
            let mut field = element(component, key("Field"));
            if let Some(field) = &mut field {
                field.fallback = custom.swap_remove("Field");
            }
            let field = field.map_or_else(Node::default, Node::from);
            custom.insert("Field".into(), watch(field));
        }
        state.custom_components = custom;
    }

    fn props(
        &self,
        field: &Field,
        paths: &Paths,
        level: &Level<'_>,
        permissions: Allowed<'_>,
    ) -> Props {
        let read_only = self.is_read_only(permissions);
        let permissions = match permissions {
            Allowed::All => true.into(),
            Allowed::No => Value::Null,
            Allowed::Some(permissions) => json!(permissions),
        };
        let mut props = component::props([
            ("field", Node::config(self.client.field(field, &self.joins))),
            ("path", paths.path.as_str().into()),
            ("permissions", permissions.into()),
            ("readOnly", read_only.into()),
            ("schemaPath", paths.schema.as_str().into()),
        ]);
        let has_rows_or_fields = matches!(
            field.kind,
            FieldKind::Array(_)
                | FieldKind::Blocks(_)
                | FieldKind::Collapsible(_)
                | FieldKind::Group(_)
                | FieldKind::Row(_)
                | FieldKind::Tabs(_)
        );
        if has_rows_or_fields {
            props.extend(component::props([
                ("indexPath", paths.index.as_str().into()),
                ("parentPath", level.paths.path.as_str().into()),
                ("parentSchemaPath", level.paths.schema.as_str().into()),
            ]));
        }
        props
    }
}

struct Own<'a> {
    field: &'a Field,
    name: &'a str,
    paths: &'a Paths,
    level: &'a Level<'a>,
    siblings: &'a DocumentRef,
    value: Option<&'a Value>,
    permissions: Allowed<'a>,
}

impl Own<'_> {
    fn place(&self, index: usize) -> Vec<PathSegment> {
        let mut place = self.level.place.clone();
        place.push(self.name.into());
        place.push(index.into());
        place
    }
}
