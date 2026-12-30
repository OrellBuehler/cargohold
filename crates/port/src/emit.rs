use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
};

use oxc::{
    ast::{
        AstKind,
        ast::{ArrayExpressionElement, Expression, ObjectPropertyKind},
    },
    span::{GetSpan, Span},
};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::{
    closure,
    graph::{Graph, Item, Loaded, Node, NodeIndex, NodeKind, Plugin},
    json::key,
    migrations::Migrations,
    module::{Definition, Module},
    packages::{Packages, packages},
    project::{FileId, Project, Resolved, Site, SiteId},
    rust::{formatted, integer, is_keyword, json, quote, snake, value_code},
    shapes::{
        self, BLOCK_SHAPE, COLLECTION_SHAPE, CONFIG, DB_NAME, DEFAULT_VALUE, FIELD, FILTER_BLOCKS,
        FILTER_OPTIONS, FILTER_SELECT, GLOBAL_SHAPE, JSON_SCHEMA, JSON_SCHEMA_OPTIONS, Kind, LABEL,
        Prop, SHARP, SHARP_COLLECTION, STARTED, Shape, Signature, TIMEZONE, UPLOAD_TRANSFORMER,
        WITH_METADATA,
    },
    translate::{
        Constant, Helper, State, blockers, checked_environment, constants, environment_guards,
        mentions, replaced, translate, variables,
    },
};

const LONG_FIELD: usize = 1500;

const WITHOUT_DEFAULT: &[&str] = &[
    "AuthStrategy",
    "Backoff",
    "Breakpoint",
    "QueryPresetConstraint",
    "TimezoneOption",
];

pub type ModuleId = usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Entity {
    Block,
    Blocks,
    Collection,
    Collections,
    Editor,
    Endpoint,
    Field,
    Fields,
    Global,
    Globals,
    Json,
}

impl Entity {
    fn output(self) -> &'static str {
        match self {
            Self::Block => "Block",
            Self::Blocks => "Vec<BlockRef>",
            Self::Collection => "Collection",
            Self::Collections => "Vec<Collection>",
            Self::Editor => "Lexical",
            Self::Endpoint => "Endpoint",
            Self::Field => "Field",
            Self::Fields => "Vec<Field>",
            Self::Global => "Global",
            Self::Globals => "Vec<Global>",
            Self::Json => "Value",
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Blocks => "blocks",
            Self::Collection => "collection",
            Self::Editor => "editor",
            Self::Collections => "collections",
            Self::Endpoint => "endpoint",
            Self::Field => "field",
            Self::Fields => "fields",
            Self::Global => "global",
            Self::Globals => "globals",
            Self::Json => "value",
        }
    }

    fn list(self) -> Option<Self> {
        match self {
            Self::Block => Some(Self::Blocks),
            Self::Collection => Some(Self::Collections),
            Self::Field => Some(Self::Fields),
            Self::Global => Some(Self::Globals),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
struct Scope {
    module: ModuleId,
    at: u32,
    entity: Option<String>,
    field: Option<String>,
    job: Option<String>,
    filter: FilterKind,
}

struct Expr {
    text: String,
    is_exact: bool,
}

impl Expr {
    fn exact(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_exact: true,
        }
    }

    fn into_exact(self) -> String {
        if self.is_exact {
            self.text
        } else {
            format!("{}.into()", self.text)
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Left {
    pub what: String,
    pub location: String,
    pub reason: &'static str,
    pub detail: Option<String>,
    pub blockers: Vec<Blocker>,
    pub file: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Blocker {
    pub what: String,
    pub reason: String,
    pub location: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct Counts {
    pub apps: usize,
    pub collections: usize,
    pub globals: usize,
    pub blocks: usize,
    pub fields: usize,
    pub endpoints: usize,
    pub functions: usize,
    pub converted_functions: usize,
    pub functions_by_hand: usize,
    pub short_functions: usize,
    pub converted_short_functions: usize,
}

mod adapters;
mod editor;
mod environment;
mod plugins;
mod schemas;
mod storage;

use environment::{Given, Step};

pub struct App {
    pub name: String,
    pub config: String,
    pub data: Value,
    pub folder: PathBuf,
}

pub struct Emitted {
    pub modules: Vec<Module>,
    pub apps: Vec<App>,
    pub left: Vec<Left>,
    pub counts: Counts,
    pub packages: Packages,
    pub plugins: Vec<(String, Plugin)>,
    pub migrations: BTreeMap<PathBuf, Migrations>,
    pub variables: BTreeMap<String, String>,
}

pub struct Emitter<'e, 'a> {
    project: &'e Project<'a>,
    graph: &'e Graph,
    modules: Vec<Module>,
    by_path: HashMap<Vec<String>, ModuleId>,
    bound: HashMap<(FileId, String), NodeIndex>,
    entities: HashMap<(NodeIndex, Entity), (ModuleId, String)>,
    handlers: HashMap<(String, &'static str), (ModuleId, String)>,
    functions: HashMap<(FunctionKey, &'static str, &'static str, String), (ModuleId, String)>,
    bodies: HashMap<(ModuleId, String), String>,
    uses: Vec<usize>,
    open: HashSet<(NodeIndex, Entity)>,
    notes: Vec<Vec<String>>,
    left: Vec<Left>,
    counts: Counts,
    migrations: BTreeMap<PathBuf, Migrations>,
    base: &'e str,
    folder: PathBuf,
    edited: Edited,
    checked: Option<&'e Value>,
    constants: HashMap<Constant, (ModuleId, String)>,
    states: BTreeMap<String, State>,
    locks: HashMap<String, (ModuleId, String)>,
    overrides: HashMap<NodeIndex, String>,
    pending: Vec<((ModuleId, String), Definition)>,
    helpers: Vec<Shared>,
    reason: Option<String>,
    chosen: Vec<(SiteId, bool)>,
    settled: HashSet<SiteId>,
    checked_settings: Vec<(FileId, Span)>,
    variables: BTreeMap<String, String>,
}

struct Shared {
    key: (FileId, u32, String),
    module: ModuleId,
    name: String,
    definition: Definition,
    constants: Vec<(ModuleId, String)>,
}

const SHORT_LINES: usize = 15;
const SHARED: &str = "shared_function_";

pub type Edited = HashMap<String, HashMap<String, String>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum FunctionKey {
    Site(SiteId),
    Node(NodeIndex),
}

impl<'e, 'a> Emitter<'e, 'a> {
    pub fn new(project: &'e Project<'a>, graph: &'e Graph, edited: Edited, base: &'e str) -> Self {
        let mut uses = vec![0; graph.nodes.len()];
        let taken = environment::spread(project, graph);
        for (index, node) in graph.nodes[..graph.used].iter().enumerate() {
            if taken.contains(&index) {
                continue;
            }
            let children: Vec<&Value> = match &node.kind {
                NodeKind::Array { items } => items.iter().collect(),
                NodeKind::Object { properties } => {
                    properties.iter().map(|(_, value)| value).collect()
                }
                _ => Vec::new(),
            };
            for child in children.into_iter().chain(&node.result) {
                if let Item::Node(index, _) = graph.item(child) {
                    uses[index] += 1;
                }
            }
        }
        let bound = graph.nodes[..graph.used]
            .iter()
            .enumerate()
            .filter_map(|(index, node)| {
                let binding = project.binding(node.site?)?;
                Some(((binding.file, binding.name), index))
            })
            .collect();
        Self {
            project,
            graph,
            modules: Vec::new(),
            by_path: HashMap::new(),
            bound,
            entities: HashMap::new(),
            handlers: HashMap::new(),
            functions: HashMap::new(),
            bodies: HashMap::new(),
            uses,
            open: HashSet::new(),
            notes: Vec::new(),
            left: Vec::new(),
            counts: Counts::default(),
            migrations: BTreeMap::new(),
            base,
            folder: project.root.clone(),
            edited,
            checked: None,
            constants: HashMap::new(),
            states: BTreeMap::new(),
            locks: HashMap::new(),
            overrides: HashMap::new(),
            pending: Vec::new(),
            helpers: Vec::new(),
            reason: None,
            checked_settings: Vec::new(),
            chosen: Vec::new(),
            settled: HashSet::new(),
            variables: variables(project, graph),
        }
    }

    pub fn emit(mut self) -> Emitted {
        let mut apps = Vec::new();
        let entries: Vec<(usize, FileId)> = self
            .graph
            .configs
            .iter()
            .enumerate()
            .filter(|(_, loaded)| loaded.error.is_none())
            .filter_map(|(index, loaded)| Some((index, self.project.file(&loaded.entry)?)))
            .collect();
        for (_, file) in &entries {
            let module = self.module_of(*file);
            self.modules[module].reserve("config");
        }
        let mut plugins = Vec::new();
        for (index, file) in entries {
            let loaded = &self.graph.configs[index];
            let name = &self.project.files[file].name;
            plugins.extend(
                loaded
                    .plugins
                    .iter()
                    .map(|plugin| (name.clone(), plugin.clone())),
            );
            apps.push(self.app(loaded, file));
        }
        self.add_checks();
        self.leave_decisions();
        self.leave_effects();
        self.counts.apps = apps.len();
        self.add_helpers();
        Emitted {
            modules: self.modules,
            apps,
            left: self.left,
            counts: self.counts,
            packages: packages(self.project),
            plugins,
            migrations: self.migrations,
            variables: self.variables,
        }
    }

    fn module(&mut self, path: Vec<String>) -> ModuleId {
        if let Some(id) = self.by_path.get(&path) {
            return *id;
        }
        if path.len() > 1 {
            self.module(path[..path.len() - 1].to_vec());
        }
        let id = self.modules.len();
        self.by_path.insert(path.clone(), id);
        self.modules.push(Module::new(path));
        id
    }

    fn module_of(&mut self, file: FileId) -> ModuleId {
        let path = module_path(self.project.name_of(file));
        self.module(path)
    }

    fn app(&mut self, loaded: &'e Loaded, file: FileId) -> App {
        let value = &loaded.config;
        self.folder = self.project.files[file]
            .path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let module = self.module_of(file);
        let is_suite = self
            .graph
            .get(value, "config")
            .is_some_and(|config| self.graph.object(config).is_some());
        let config = if is_suite {
            self.graph.get(value, "config").unwrap_or(value)
        } else {
            value
        };
        let scope = Scope {
            module,
            at: u32::MAX,
            entity: None,
            field: None,
            job: None,
            filter: FilterKind::Relation,
        };
        self.notes.push(Vec::new());
        let mut body = String::from("config");
        self.setters(&scope, CONFIG, config, "", &[], &mut body);
        if self.graph.get(value, "disableAutoLogin") == Some(&Value::Bool(true)) {
            body = match body.contains("AdminConfig::new()") {
                true => body.replacen(
                    "AdminConfig::new()",
                    "AdminConfig::new()\n.auto_login(false)",
                    1,
                ),
                false => format!("{body}\n.admin(AdminConfig::new().auto_login(false))"),
            };
        }
        for timer in &loaded.timers {
            if let Some(work) = self.function(&scope, "timer", &STARTED, &timer.work) {
                body.push_str(&format!("\n.after_init(every({}, {work}))", timer.delay));
            }
        }
        let notes = self.notes.pop().unwrap_or_default();
        body.push_str(&not_ported(
            &notes,
            &["cors", "csrf", "secret", "serverURL"],
        ));
        self.modules[module].add(Definition {
            name: "config".into(),
            at: u32::MAX,
            notes,
            original: None,
            signature: "(config: Config) -> Config".into(),
            body,
            is_async: false,
            is_public: true,
        });
        let mut data = self.graph.json(config);
        self.relative_paths(&mut data);
        if let Some(plugins) = data.get_mut("plugins") {
            *plugins = Value::Array(Vec::new());
        }
        App {
            name: app_name(&self.project.files[file].name),
            config: format!("{}::config", self.modules[module].path.join("::")),
            data,
            folder: self.folder.clone(),
        }
    }

    fn relative_paths(&self, data: &mut Value) {
        match data {
            Value::String(text) => *text = self.path(text),
            Value::Array(items) => items.iter_mut().for_each(|item| self.relative_paths(item)),
            Value::Object(object) => {
                object
                    .values_mut()
                    .for_each(|item| self.relative_paths(item));
            }
            _ => {}
        }
    }

    fn setters(
        &mut self,
        scope: &Scope,
        props: &'static [Prop],
        value: &'e Value,
        owner: &str,
        skip: &[&str],
        out: &mut String,
    ) {
        let mut others = Map::new();
        for step in self.steps(value) {
            let (name, item) = match step {
                Step::Property(name, item) => (name, item),
                Step::Choice(site) => {
                    self.choose(scope, site, value, owner, out, |this, value, out| {
                        this.setters(scope, props, value, owner, skip, out);
                    });
                    continue;
                }
            };
            let name = name.as_str();
            if skip.contains(&name) {
                continue;
            }
            let path = join(owner, name);
            let Some(prop) = props.iter().find(|prop| prop.key == name) else {
                match props.iter().find(|prop| prop.key == "*") {
                    Some(_) => {
                        others.insert(name.into(), self.graph.json(item));
                    }
                    None => self.leave(scope, value, &path, name, "has no counterpart yet"),
                }
                continue;
            };
            self.setter(scope, prop, item, value, &path, out);
        }
        if !others.is_empty() {
            out.push_str(&format!("\n.other(document! {})", json(&others.into())));
        }
    }

    fn setter(
        &mut self,
        scope: &Scope,
        prop: &'static Prop,
        item: &'e Value,
        parent: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        let name = match prop.setter {
            "" => prop.key,
            setter => setter,
        };
        match self.environment(&prop.kind, parent, prop.key, item) {
            Given::Unused if item.is_null() && !takes_null(&prop.kind) => {}
            Given::Unused => self.set(scope, prop, item, parent, path, out),
            Given::Code(code) => out.push_str(&match prop.kind {
                Kind::Flag => format!("\n.when({code}, |options| options.{name}())"),
                _ => format!("\n.{name}({code})"),
            }),
            Given::Optional(code) => {
                let owner = environment::name_of(out);
                out.push_str(&format!(
                    "\n.when_some({code}, |{owner}, value| {owner}.{name}(value))"
                ));
            }
            Given::Choice(site) => {
                self.choose(scope, site, parent, path, out, |this, value, out| {
                    let is_given = !value.is_null() || takes_null(&prop.kind);
                    if value.is_object() || is_given && this.fits(&prop.kind, value) {
                        this.set(scope, prop, value, parent, path, out);
                    }
                });
            }
            Given::Kept(reason) => {
                self.leave_kept(scope, parent, path, prop.key, reason);
                self.set(scope, prop, item, parent, path, out);
            }
            Given::Unclear => self.leave_unclear(scope, parent, path, prop.key),
        }
    }

    fn set(
        &mut self,
        scope: &Scope,
        prop: &'static Prop,
        item: &'e Value,
        parent: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        let name = match prop.setter {
            "" => prop.key,
            setter => setter,
        };
        let mut set = |argument: String| {
            out.push_str("\n.");
            out.push_str(name);
            out.push('(');
            out.push_str(&argument);
            out.push(')');
        };
        match prop.kind {
            Kind::Changes(change) => self.change(scope, change, item, (parent, prop, path), out),
            Kind::Skip => {}
            Kind::Editor if item.is_null() => {}
            Kind::Custom => self.custom(scope, item, path, out),
            Kind::Entries(kind) => self.entries(scope, name, kind, (item, parent, path), out),
            Kind::Handlers(signature) => self.handlers(scope, name, signature, item, out),
            Kind::Oauth => self.oauth(scope, item, path, out),
            Kind::PaymentMethods => self.payment_methods(scope, item, path, out),
            Kind::Sentry => {
                let reason = "is built in, set `SENTRY_DSN`";
                self.leave(scope, parent, path, prop.key, reason);
                set(closure::variable_or_empty("SENTRY_DSN"));
            }
            Kind::Tools => self.tools(scope, name, (item, parent, path), out),
            Kind::WithMetadata if self.graph.is_function(item) => {
                if let Some(keeps) = self.function(scope, name, &WITH_METADATA, item) {
                    out.push_str(&format!("\n.with_metadata_when({keeps})"));
                }
            }
            Kind::Editor => {
                if let Some(editor) = self.editor(scope, item, parent, path) {
                    set(editor);
                }
            }
            Kind::Database => self.database(scope, item, parent, path, out),
            Kind::Email => self.email(scope, item, parent, path, out),
            Kind::CloudCollections => self.cloud_collections(scope, item, path, out),
            Kind::Jsx => match self.graph.item(item) {
                Item::Node(_, Node { site: None, .. }) => set("code_converter()".into()),
                _ => self.leave(scope, parent, path, prop.key, "needs to be written by hand"),
            },
            Kind::KeyValue => self.key_value(scope, item, parent, path, out),
            Kind::Storage => self.storage(scope, item, parent, path, out),
            Kind::SmtpLogin => self.smtp_login(scope, item, path, out),
            Kind::SmtpOptions => self.smtp(scope, item, path, out),
            Kind::SmtpService => self.smtp_service(scope, item, parent, path, out),
            Kind::SmtpTransport => self.smtp_transport(scope, item, parent, path, out),
            Kind::Flag => match item {
                Value::Bool(true) => set(String::new()),
                Value::Bool(false) | Value::Null => {}
                _ => self.leave(scope, parent, path, prop.key, "has an unknown form"),
            },
            Kind::Group(props) => {
                if self.graph.object(item).is_some() {
                    self.setters(scope, props, item, path, &[], out);
                } else if !item.is_null() {
                    self.leave(scope, parent, path, prop.key, "has an unknown form");
                }
            }
            Kind::Endpoints if item == &Value::Bool(false) => {
                out.push_str("\n.endpoints(false)");
            }
            Kind::Endpoints => {
                self.each_chosen(
                    scope,
                    name,
                    &Kind::Endpoint,
                    item,
                    (parent, prop.key, path),
                    out,
                );
            }
            Kind::Each(kind) => {
                self.each_chosen(scope, name, kind, item, (parent, prop.key, path), out);
            }
            Kind::SaveToJwt => match item {
                Value::Bool(true) => out.push_str("\n.save_to_jwt()"),
                Value::Bool(false) => out.push_str("\n.leave_out_of_jwt()"),
                Value::String(text) => {
                    out.push_str(&format!("\n.save_to_jwt_as({})", quote(text)));
                }
                _ => {}
            },
            Kind::Virtual => match item {
                Value::Bool(true) => out.push_str("\n.virtual_field()"),
                Value::String(text) => {
                    out.push_str(&format!("\n.virtual_path({})", quote(text)));
                }
                _ => {}
            },
            Kind::Label
                if item == &Value::Bool(false) && scope.field.is_some() && path == "label" =>
            {
                out.push_str("\n.without_label()");
            }
            Kind::JsonSchema if self.graph.array(item).is_some() => {
                for function in self.graph.array(item).into_iter().flatten() {
                    if let Some(function) =
                        self.function(scope, "json_schema", &JSON_SCHEMA, function)
                    {
                        out.push_str(&format!("\n.json_schema_override({function})"));
                    }
                }
            }
            _ => {
                if item.is_null() && !takes_null(&prop.kind) {
                    return;
                }
                if !self.fits(&prop.kind, item) {
                    self.leave(scope, parent, path, prop.key, "has an unknown form");
                    return;
                }
                if let Some(argument) = self.argument(scope, &prop.kind, item, name, path) {
                    set(argument);
                }
            }
        }
    }

    fn each(
        &mut self,
        scope: &Scope,
        setter: &str,
        kind: &'static Kind,
        list: &'e Value,
        path: &str,
        out: &mut String,
    ) {
        let single = [list];
        let items: Vec<&'e Value> = match self.graph.array(list) {
            Some(items) => items.iter().collect(),
            None if list.is_null() => return,
            None => single.to_vec(),
        };
        if items.iter().any(|item| self.place_of(item).is_some()) {
            return self.with_default_fields(scope, setter, &items, out);
        }
        let entity = entity_of(kind);
        let is_top_block =
            entity == Some(Entity::Block) && scope.entity.is_none() && scope.field.is_none();
        if let Some(entity) = entity.and_then(Entity::list)
            && !is_top_block
        {
            let extends = matches!(entity, Entity::Collections | Entity::Globals);
            let segments = self.segments(list, entity);
            let has_named = segments
                .iter()
                .any(|segment| matches!(segment, Segment::Named(_)));
            if has_named {
                if !extends && segments.len() > 1 {
                    let parts: Vec<String> = segments
                        .into_iter()
                        .map(|segment| match segment {
                            Segment::Named(list) => self.list(scope, entity, list),
                            Segment::Items(items) => self.vector(scope, entity, &items),
                        })
                        .collect();
                    out.push_str(&format!("\n.{setter}s([{}].concat())", parts.join(", ")));
                    return;
                }
                for segment in segments {
                    match segment {
                        Segment::Named(list) => {
                            let list = self.list(scope, entity, list);
                            out.push_str(&format!("\n.{setter}s({list})"));
                        }
                        Segment::Items(items) => {
                            for item in items {
                                if let Some(expr) = self.entity(scope, kind, item) {
                                    out.push_str(&format!("\n.{setter}({})", expr.text));
                                }
                            }
                        }
                    }
                }
                return;
            }
        }
        for item in items {
            let argument = match kind {
                Kind::Function(signature) => self.function(scope, setter, signature, item),
                Kind::Plugin => self.plugin(scope, item, list, path),
                _ if entity.is_some() => self.entity(scope, kind, item).map(|expr| expr.text),
                _ => self.argument(scope, kind, item, setter, path),
            };
            if let Some(argument) = argument {
                out.push_str(&format!("\n.{setter}({argument})"));
            }
        }
    }

    fn segments(&self, list: &'e Value, entity: Entity) -> Vec<Segment<'e>> {
        let Some(items) = self.graph.array(list) else {
            return Vec::new();
        };
        if self.is_named_list(list) {
            return vec![Segment::Named(list)];
        }
        let all = || vec![Segment::Items(items.iter().collect())];
        let Item::Node(
            _,
            Node {
                site: Some(site), ..
            },
        ) = self.graph.item(list)
        else {
            return all();
        };
        let AstKind::ArrayExpression(array) = self.project.kind(*site) else {
            return all();
        };
        let file = self.project.sites[*site].file;
        let mut segments: Vec<Segment<'e>> = Vec::new();
        let mut at = 0;
        for element in &array.elements {
            match element {
                ArrayExpressionElement::SpreadElement(spread) => {
                    let Some(index) = self.bound_node(file, &spread.argument) else {
                        return all();
                    };
                    let NodeKind::Array { items: spread } = &self.graph.nodes[index].kind else {
                        return all();
                    };
                    if spread.is_empty() || items.get(at..at + spread.len()) != Some(spread) {
                        return all();
                    }
                    let Some(value) = self.reference_to(index) else {
                        return all();
                    };
                    segments.push(Segment::Named(value));
                    at += spread.len();
                }
                _ => {
                    let Some(item) = items.get(at) else {
                        return all();
                    };
                    match segments.last_mut() {
                        Some(Segment::Items(items)) => items.push(item),
                        _ => segments.push(Segment::Items(vec![item])),
                    }
                    at += 1;
                }
            }
        }
        if at != items.len() || entity.list().is_some() {
            return all();
        }
        segments
    }

    fn reference_to(&self, index: NodeIndex) -> Option<&'e Value> {
        self.graph.references.get(index)
    }

    fn bound_node(&self, file: FileId, expression: &Expression<'a>) -> Option<NodeIndex> {
        let Expression::Identifier(identifier) = expression.get_inner_expression() else {
            return None;
        };
        let scoping = self.project.files[file].semantic.scoping();
        let symbol = scoping
            .get_reference(identifier.reference_id())
            .symbol_id()?;
        let binding = match self.project.resolve(file, symbol) {
            Resolved::Local(file, symbol) => {
                let scoping = self.project.files[file].semantic.scoping();
                (file, scoping.symbol_name(symbol).to_string())
            }
            Resolved::Default(file) => (file, "default".into()),
            Resolved::Package(..) | Resolved::Unknown => return None,
        };
        self.bound.get(&binding).copied()
    }

    fn is_named_list(&self, list: &Value) -> bool {
        match self.graph.item(list) {
            Item::Node(index, node) => match &node.kind {
                NodeKind::Array { items } => {
                    let is_bound = node
                        .site
                        .is_some_and(|site| self.project.binding(site).is_some());
                    items.len() > 1 && (is_bound || self.uses[index] > 1)
                }
                _ => false,
            },
            _ => false,
        }
    }

    fn list(&mut self, scope: &Scope, entity: Entity, list: &'e Value) -> String {
        let Item::Node(index, _) = self.graph.item(list) else {
            return "Vec::new()".into();
        };
        self.named(scope, entity, index, |this, scope| {
            let items: Vec<&'e Value> = this.graph.array(list).into_iter().flatten().collect();
            Some(this.vector(scope, entity, &items))
        })
        .unwrap_or_else(|| "Vec::new()".into())
    }

    fn vector(&mut self, scope: &Scope, entity: Entity, items: &[&'e Value]) -> String {
        let kind = match entity {
            Entity::Blocks => &Kind::Block,
            Entity::Collections => &Kind::Collection,
            Entity::Globals => &Kind::Global,
            _ => &Kind::Field,
        };
        let items: Vec<String> = items
            .iter()
            .filter_map(|item| self.entity(scope, kind, item))
            .map(|expr| match entity {
                Entity::Blocks => format!("{}.into()", expr.text),
                _ => expr.into_exact(),
            })
            .collect();
        format!("vec![{}]", items.join(", "))
    }

    fn entity(&mut self, scope: &Scope, kind: &'static Kind, value: &'e Value) -> Option<Expr> {
        let entity = entity_of(kind)?;
        let (index, node) = match self.graph.item(value) {
            Item::Node(index, node) if matches!(node.kind, NodeKind::Object { .. }) => {
                (index, node)
            }
            Item::Plain(Value::String(slug)) if entity == Entity::Block => {
                return Some(Expr {
                    text: quote(slug),
                    is_exact: false,
                });
            }
            _ => {
                self.leave(scope, value, entity.suffix(), "", "has an unknown form");
                return None;
            }
        };
        let is_bound = node
            .site
            .is_some_and(|site| self.project.binding(site).is_some());
        let is_named = (is_bound
            || self.uses[index] > 1
            || matches!(entity, Entity::Collection | Entity::Global | Entity::Block))
            && !self.holds_default_fields(value);
        if is_named || self.entities.contains_key(&(index, entity)) {
            let call = self.named(scope, entity, index, |this, scope| {
                this.entity_body(scope, entity, value)
                    .map(|expr| match entity {
                        Entity::Field => expr.into_exact(),
                        _ => expr.text,
                    })
            })?;
            return Some(Expr::exact(call));
        }
        if !self.open.insert((index, entity)) {
            self.leave(scope, value, entity.suffix(), "", "refers to itself");
            return None;
        }
        let expr = self.entity_body(scope, entity, value);
        self.open.remove(&(index, entity));
        let expr = expr?;
        if entity == Entity::Field
            && expr.text.len() > LONG_FIELD
            && has_children(self.graph, value)
            && !self.holds_default_fields(value)
        {
            let call = self.define(scope, entity, index, Vec::new(), expr.into_exact());
            return Some(Expr::exact(call));
        }
        Some(expr)
    }

    fn named(
        &mut self,
        scope: &Scope,
        entity: Entity,
        index: NodeIndex,
        body: impl FnOnce(&mut Self, &Scope) -> Option<String>,
    ) -> Option<String> {
        if let Some((module, name)) = self.entities.get(&(index, entity)) {
            return Some(call(*module, name));
        }
        if !self.open.insert((index, entity)) {
            let value = self.reference_to(index)?;
            self.leave(scope, value, entity.suffix(), "", "refers to itself");
            return None;
        }
        let scope = self.scope_of(scope, entity, index);
        self.notes.push(Vec::new());
        let body = body(self, &scope);
        let notes = self.notes.pop().unwrap_or_default();
        self.open.remove(&(index, entity));
        let mut body = body?;
        if matches!(entity, Entity::Collection) {
            body.push_str(&not_ported(&notes, &["auth"]));
        }
        Some(self.define(&scope, entity, index, notes, body))
    }

    fn scope_of(&mut self, scope: &Scope, entity: Entity, index: NodeIndex) -> Scope {
        let node = &self.graph.nodes[index];
        let site = node.site.map(|site| self.project.sites[site]);
        let is_elsewhere = node
            .site
            .is_some_and(|site| self.project.binding(site).is_some())
            || self.uses[index] > 1;
        let mut inner = scope.clone();
        if let Some(site) = site {
            let module = self.module_of(site.file);
            if is_elsewhere || module == scope.module {
                inner.at = site.span.start;
            }
            if is_elsewhere {
                inner.module = module;
            }
        }
        if matches!(
            entity,
            Entity::Collection | Entity::Global | Entity::Block | Entity::Fields | Entity::Field
        ) && (is_elsewhere || !matches!(entity, Entity::Field))
        {
            inner.entity = self.own_name(entity, index).or(inner.entity);
            inner.field = None;
        }
        inner
    }

    fn own_name(&self, entity: Entity, index: NodeIndex) -> Option<String> {
        let value = self.reference_to(index)?;
        let text = |key| self.graph.text(value, key);
        let name = match entity {
            Entity::Block | Entity::Collection | Entity::Global => text("slug").map(snake),
            Entity::Field => text("name")
                .or_else(|| text("label"))
                .or_else(|| text("type"))
                .map(snake),
            Entity::Endpoint => {
                let path = snake(text("path").unwrap_or("root"));
                Some(format!("{}_{path}", snake(text("method").unwrap_or("get"))))
            }
            _ => None,
        };
        let binding = || {
            let binding = self.project.binding(self.graph.nodes[index].site?)?;
            (binding.name != "default").then(|| snake(&binding.name))
        };
        match entity {
            Entity::Block | Entity::Collection | Entity::Global => name.or_else(binding),
            _ => binding().or(name),
        }
    }

    fn define(
        &mut self,
        scope: &Scope,
        entity: Entity,
        index: NodeIndex,
        notes: Vec<String>,
        body: String,
    ) -> String {
        let dedupe = (scope.module, format!("{} {body}", entity.output()));
        if let Some(name) = self.bodies.get(&dedupe) {
            let name = name.clone();
            let call = call(scope.module, &name);
            self.entities.insert((index, entity), (scope.module, name));
            return call;
        }
        let site = self.graph.nodes[index].site;
        let binding = site
            .and_then(|site| self.project.binding(site))
            .filter(|binding| binding.name != "default")
            .map(|binding| snake(&binding.name));
        let suffix = entity.suffix();
        let mut candidates = Vec::new();
        candidates.extend(binding);
        if let Some(own) = self.own_name(entity, index) {
            candidates.push(own.clone());
            candidates.push(format!("{own}_{suffix}"));
            if let Some(entity) = scope.entity.as_ref().filter(|entity| **entity != own) {
                candidates.push(format!("{entity}_{own}"));
                candidates.push(format!("{entity}_{own}_{suffix}"));
            }
        } else {
            candidates.extend(scope.entity.as_ref().map(|own| format!("{own}_{suffix}")));
            candidates.push(suffix.into());
        }
        let name = self.modules[scope.module].name(&candidates);
        self.bodies.insert(dedupe, name.clone());
        self.modules[scope.module].add(Definition {
            name: name.clone(),
            at: scope.at,
            notes,
            original: None,
            signature: format!("() -> {}", entity.output()),
            body,
            is_async: false,
            is_public: false,
        });
        let call = call(scope.module, &name);
        self.entities.insert((index, entity), (scope.module, name));
        call
    }

    fn entity_body(&mut self, scope: &Scope, entity: Entity, value: &'e Value) -> Option<Expr> {
        match entity {
            Entity::Block => {
                self.counts.blocks += 1;
                self.shape(scope, &BLOCK_SHAPE, value, "")
                    .map(|(text, _)| Expr::exact(text))
            }
            Entity::Collection => {
                self.counts.collections += 1;
                self.shape(scope, &COLLECTION_SHAPE, value, "")
                    .map(|(text, _)| Expr::exact(text))
            }
            Entity::Global => {
                self.counts.globals += 1;
                self.shape(scope, &GLOBAL_SHAPE, value, "")
                    .map(|(text, _)| Expr::exact(text))
            }
            Entity::Endpoint => self.endpoint(scope, value).map(Expr::exact),
            Entity::Editor => None,
            Entity::Field => self.field(scope, value),
            Entity::Json => Some(Expr::exact(format!("json!({})", self.json(scope, value)))),
            Entity::Blocks | Entity::Collections | Entity::Fields | Entity::Globals => None,
        }
    }

    fn shape(
        &mut self,
        scope: &Scope,
        shape: &'static Shape,
        value: &'e Value,
        path: &str,
    ) -> Option<(String, bool)> {
        self.graph.object(value)?;
        let mut inner = scope.clone();
        if matches!(shape.name, "Task" | "Workflow") {
            inner.job = self.graph.text(value, "slug").map(snake);
        }
        let scope = &inner;
        let mut out = String::from(shape.name);
        if matches!(shape.name, "CollectionAccess" | "GlobalAccess") {
            out.push_str("::default()");
        } else {
            let arguments: Vec<String> = shape
                .new
                .iter()
                .map(|(name, kind)| {
                    let argument = self.positional(scope, kind, value, name, path);
                    argument.unwrap_or_else(|| "\"\"".into())
                })
                .collect();
            let arguments = arguments.join(", ");
            let own_name = shape.name.rsplit("::").next().unwrap_or_default();
            out.push_str(&match own_name.starts_with(char::is_lowercase) {
                true => format!("({arguments})"),
                false => format!("::new({arguments})"),
            });
        }
        let length = out.len();
        let skip: Vec<&str> = shape.new.iter().map(|(name, _)| *name).collect();
        self.setters(scope, shape.props, value, path, &skip, &mut out);
        let is_plain = out.len() == length;
        Some((out, is_plain))
    }

    fn positional(
        &mut self,
        scope: &Scope,
        kind: &'static Kind,
        parent: &'e Value,
        name: &str,
        path: &str,
    ) -> Option<String> {
        let item = self.graph.get(parent, name).unwrap_or(&Value::Null);
        match self.environment(kind, parent, name, item) {
            Given::Code(code) => return Some(code),
            Given::Optional(code) => {
                let variable = code.strip_suffix(".ok()").unwrap_or(&code);
                return Some(format!("{variable}.unwrap_or_default()"));
            }
            Given::Unclear => {
                self.leave_unclear(scope, parent, &join(path, name), name);
                return None;
            }
            Given::Kept(reason) => {
                self.leave_kept(scope, parent, &join(path, name), name, reason);
            }
            Given::Choice(_) | Given::Unused => {}
        }
        match kind {
            _ if !self.fits(kind, item) => None,
            Kind::List(_) => self.exact(scope, kind, item, name, path),
            _ => self.argument(scope, kind, item, name, path),
        }
    }

    fn literal(
        &mut self,
        scope: &Scope,
        shape: &'static Shape,
        value: &'e Value,
        path: &str,
    ) -> Option<String> {
        let mut fields = Vec::new();
        let mut others = Vec::new();
        let named = shape.props.iter().filter(|prop| prop.key != "*").count();
        self.graph.object(value)?;
        for step in self.steps(value) {
            let Step::Property(name, item) = step else {
                self.leave_unclear(scope, value, path, "");
                continue;
            };
            let name = name.as_str();
            let own = join(path, name);
            let Some(prop) = shape.props.iter().find(|prop| prop.key == name) else {
                match shape.props.iter().find(|prop| prop.key == "*") {
                    Some(prop) => {
                        if let Kind::Map(kind) = prop.kind
                            && let Some(text) = self.typed(scope, kind, item, name, &own)
                        {
                            others.push(format!("({}.to_string(), {text})", quote(name)));
                        }
                    }
                    None => self.leave(scope, value, &own, name, "has no counterpart yet"),
                }
                continue;
            };
            if matches!(prop.kind, Kind::Skip) {
                continue;
            }
            let text = match self.environment(&prop.kind, value, prop.key, item) {
                Given::Unused if item.is_null() && !takes_null(&prop.kind) => continue,
                Given::Unused | Given::Kept(_) if !self.fits(&prop.kind, item) => {
                    self.leave(scope, value, &own, name, "has an unknown form");
                    continue;
                }
                Given::Unused => self.exact(scope, &prop.kind, item, prop.setter, &own),
                Given::Kept(reason) => {
                    self.leave_kept(scope, value, &own, name, reason);
                    self.exact(scope, &prop.kind, item, prop.setter, &own)
                }
                Given::Code(code) => Some(code),
                Given::Optional(code) => Some(format!("{code}.unwrap_or_default()")),
                Given::Choice(site) => self.either(site, |this, item| {
                    this.exact(scope, &prop.kind, item, prop.setter, &own)
                }),
                Given::Unclear => {
                    self.leave_unclear(scope, value, &own, name);
                    None
                }
            };
            if let Some(text) = text {
                fields.push(format!("{}: {text}", prop.setter));
            }
        }
        if !others.is_empty() {
            fields.push(format!("other: [{}].into()", others.join(", ")));
        }
        if fields.is_empty() {
            return Some(format!("{}::default()", shape.name));
        }
        if WITHOUT_DEFAULT.contains(&shape.name) {
            for prop in shape.props {
                let default = match prop.kind {
                    Kind::List(_) => "Vec::new()",
                    Kind::Maybe(_) => "None",
                    Kind::Json => "Value::Null",
                    _ => "String::new()",
                };
                if self.graph.get(value, prop.key).is_none() {
                    fields.push(format!("{}: {default}", prop.setter));
                }
            }
        }
        let is_complete = fields.len() == named && named == shape.props.len();
        if !is_complete {
            fields.push(format!("..{}::default()", shape.name));
        }
        Some(format!("{} {{ {} }}", shape.name, fields.join(", ")))
    }

    fn endpoint(&mut self, scope: &Scope, value: &'e Value) -> Option<String> {
        self.counts.endpoints += 1;
        let method = self.graph.text(value, "method").unwrap_or("get");
        let path = quote(self.graph.text(value, "path").unwrap_or_default());
        let mut inner = scope.clone();
        inner.field = self.own_name(Entity::Endpoint, self.index(value)?);
        let handler = self.graph.get(value, "handler")?;
        let handler = self.function(&inner, "handler", &shapes::ENDPOINT, handler)?;
        let mut out = format!("Endpoint::{}({path}, {handler})", method.to_lowercase());
        for (name, item) in self.graph.object(value)? {
            match name.as_str() {
                "path" | "method" | "handler" | "root" => {}
                "disableAuth" if item == &Value::Bool(true) => out.push_str(".without_auth()"),
                "disableAuth" => {}
                "custom" => {
                    let custom = self.json(scope, item);
                    out.push_str(&format!("\n.custom(document! {custom})"));
                }
                _ => self.leave(
                    scope,
                    value,
                    &join("endpoint", name),
                    name,
                    "has no counterpart yet",
                ),
            }
        }
        Some(out)
    }

    fn index(&self, value: &Value) -> Option<NodeIndex> {
        match self.graph.item(value) {
            Item::Node(index, _) => Some(index),
            _ => None,
        }
    }

    fn field(&mut self, scope: &Scope, value: &'e Value) -> Option<Expr> {
        self.counts.fields += 1;
        if let Some(text) = self.package_field(scope, value) {
            return Some(Expr {
                text,
                is_exact: false,
            });
        }
        let kind = self.graph.text(value, "type").unwrap_or("tab");
        let name = self.graph.text(value, "name");
        let label = self
            .graph
            .get(value, "label")
            .filter(|label| !label.is_null() && *label != &Value::Bool(false));
        let mut inner = scope.clone();
        inner.field = Some(match name {
            Some(name) => snake(name),
            None => match label.and_then(Value::as_str) {
                Some(label) => snake(label),
                None => snake(kind),
            },
        });
        inner.filter = match kind {
            "select" => FilterKind::Select,
            "blocks" => FilterKind::Blocks,
            _ => FilterKind::Relation,
        };
        let mut skip = vec!["type", "name"];
        let quoted = name.map(quote);
        let label = match (kind, name) {
            ("collapsible", _) | ("tab", None) => match label {
                Some(label) => {
                    skip.push("label");
                    self.argument(&inner, &Kind::Label, label, "label", "label")
                }
                None => None,
            },
            _ => None,
        };
        let parts: &[&str] = match (kind, name) {
            ("collapsible", _) | ("tab", None) => &["label"],
            ("select" | "radio", _) => &["name", "options"],
            ("relationship" | "upload", _) => &["name", "relationTo"],
            ("join", _) => &["name", "collection", "on"],
            _ => &["name"],
        };
        if !self.check_parts(scope, value, "field", parts) {
            return None;
        }
        let options = |this: &mut Self| {
            let options = this.graph.get(value, "options");
            options.map_or_else(|| "[]".into(), |options| this.options(&inner, options))
        };
        let relation = |this: &Self, key| {
            let relation = this.graph.get(value, key).map(|to| this.graph.json(to));
            relation.as_ref().map_or_else(|| "\"\"".into(), json)
        };
        let start = match (kind, quoted) {
            ("collapsible", _) => match label {
                Some(label) => format!("collapsible({label})"),
                None => "unlabeled_collapsible()".into(),
            },
            ("row", _) => "row()".into(),
            ("tabs", _) => "tabs()".into(),
            ("group", None) => "unnamed_group()".into(),
            ("tab", None) => format!("unnamed_tab({})", label.unwrap_or_else(|| "\"\"".into())),
            ("slug", None) => "slug(\"slug\")".into(),
            ("select" | "radio", name) => {
                skip.push("options");
                let options = options(self);
                format!("{kind}({}, {options})", name.unwrap_or_default())
            }
            ("relationship" | "upload", name) => {
                skip.push("relationTo");
                let to = relation(self, "relationTo");
                format!("{kind}({}, {to})", name.unwrap_or_default())
            }
            ("join", name) => {
                skip.extend(["collection", "on"]);
                let to = relation(self, "collection");
                let on = quote(self.graph.text(value, "on").unwrap_or_default());
                format!("join({}, {to}, {on})", name.unwrap_or_default())
            }
            (
                "array" | "blocks" | "checkbox" | "code" | "date" | "email" | "group" | "json"
                | "number" | "point" | "richText" | "tab" | "text" | "textarea" | "ui" | "slug",
                Some(name),
            ) => format!("{}({name})", snake(kind)),
            _ => {
                self.leave(scope, value, "field", "type", "has an unknown type");
                return None;
            }
        };
        let mut out = start;
        if kind == "tab" && name.is_some() {
            inner.field = name.map(snake);
        }
        if kind == "slug" {
            for (key, setter) in [("required", ".optional()"), ("unique", ".not_unique()")] {
                skip.push(key);
                if self.graph.get(value, key) == Some(&Value::Bool(false)) {
                    out.push_str(&format!("\n{setter}"));
                }
            }
        }
        self.setters(&inner, FIELD, value, "", &skip, &mut out);
        Some(Expr {
            text: out,
            is_exact: false,
        })
    }

    fn options(&mut self, scope: &Scope, options: &'e Value) -> String {
        let items = self.graph.array(options).unwrap_or_default();
        let is_plain = items.iter().all(Value::is_string);
        let mut is_labeled = !items.is_empty();
        let mut texts = Vec::new();
        for item in items {
            if let Some(text) = item.as_str() {
                is_labeled = false;
                texts.push((quote(text), None));
                continue;
            }
            let value = quote(self.graph.text(item, "value").unwrap_or_default());
            let label = self.graph.get(item, "label").unwrap_or(&Value::Null);
            is_labeled &= label.is_string();
            let label = match self.fits(&Kind::Label, label) {
                true => self.argument(scope, &Kind::Label, label, "label", "options.label"),
                false => None,
            };
            texts.push((value, Some(label.unwrap_or_else(|| "\"\"".into()))));
        }
        let texts: Vec<String> = texts
            .into_iter()
            .map(|(value, label)| match label {
                None if is_plain => value,
                None => format!("SelectOption::from({value})"),
                Some(label) if is_labeled => format!("({value}, {label})"),
                Some(label) => format!("SelectOption::from(({value}, {label}))"),
            })
            .collect();
        if texts.is_empty() {
            return "Vec::<SelectOption>::new()".into();
        }
        format!("[{}]", texts.join(", "))
    }

    fn transformers(&mut self, scope: &Scope, list: &'e Value, path: &str) -> Option<String> {
        let mut transformers = Vec::new();
        for item in self.graph.array(list)? {
            let call = match self.graph.item(item) {
                Item::Node(_, node) => node.call.as_ref(),
                _ => None,
            };
            let is_sharp = call.is_some_and(|call| self.callee(call.site) == "sharpTransformer");
            let text = match (is_sharp, call) {
                (true, Some(call)) => self.sharp(scope, call.args.first(), path),
                _ => self.shape(scope, &UPLOAD_TRANSFORMER, item, path)?.0,
            };
            transformers.push((is_sharp, text));
        }
        let is_mixed = transformers.iter().any(|(is_sharp, _)| !is_sharp);
        let transformers: Vec<String> = transformers
            .into_iter()
            .map(|(is_sharp, text)| match is_sharp && is_mixed {
                true => format!("{text}.into()"),
                false => text,
            })
            .collect();
        (!transformers.is_empty()).then(|| format!("[{}]", transformers.join(", ")))
    }

    fn sharp(&mut self, scope: &Scope, options: Option<&'e Value>, path: &str) -> String {
        let mut text = String::from("sharp_transformer()");
        let Some(options) = options else {
            return text;
        };
        self.setters(scope, SHARP, options, path, &["collections"], &mut text);
        let collections = self.graph.get(options, "collections");
        for (slug, own) in collections
            .and_then(|collections| self.graph.object(collections))
            .into_iter()
            .flatten()
        {
            let path = format!("{path}.{slug}");
            if let Some((own, _)) = self.shape(scope, &SHARP_COLLECTION, own, &path) {
                text.push_str(&format!("\n.collection({}, {own})", quote(slug)));
            }
        }
        text
    }

    fn fits(&self, kind: &Kind, value: &Value) -> bool {
        let is_object = || self.graph.object(value).is_some();
        let is_function = || self.graph.is_function(value);
        let is_array = || self.graph.array(value).is_some();
        match kind {
            Kind::Bool | Kind::Flag | Kind::Not => value.is_boolean(),
            Kind::Text | Kind::Path => value.is_string(),
            Kind::Texts => value.is_string() || self.fits(&Kind::List(&Kind::Text), value),
            Kind::Languages => self.graph.object(value).is_some_and(|languages| {
                languages
                    .iter()
                    .all(|(_, language)| self.graph.text(language, "dateFNSKey").is_some())
            }),
            Kind::Handler(_) => is_function() || is_array() || value.is_string(),
            Kind::Int | Kind::Count | Kind::Milliseconds | Kind::Port | Kind::Usize => {
                value.is_i64()
            }
            Kind::Float => value.is_number(),
            Kind::Function(_) | Kind::Called(..) => is_function(),
            Kind::Always(_) => value.is_string() || is_array(),
            Kind::Args(parts) => parts.iter().all(|(name, kind)| {
                self.graph
                    .get(value, name)
                    .is_some_and(|part| self.fits(kind, part))
            }),
            Kind::Uri => {
                value.is_string()
                    || matches!(self.graph.item(value), Item::Node(_, node)
                        if matches!(&node.kind, NodeKind::Other { name, .. } if name == "ResourceTemplate"))
            }
            Kind::Currency => is_object(),
            Kind::List(kind) => self
                .graph
                .array(value)
                .is_some_and(|items| items.iter().all(|item| self.fits(kind, item))),
            Kind::Struct(_) | Kind::Shape(_) | Kind::Document | Kind::Map(_) | Kind::Select => {
                is_object()
            }
            Kind::Where => is_object(),
            Kind::Toggle(kind) => value.is_boolean() || self.fits(kind, value),
            Kind::Maybe(kind) | Kind::Variant(_, kind) => self.fits(kind, value),
            Kind::Or(first, second) => self.fits(first, value) || self.fits(second, value),
            Kind::Enumeration(_, options) => {
                let text = option_text(value);
                options.iter().any(|(option, _)| *option == text)
            }
            Kind::Label => {
                value.is_string()
                    || value == &Value::Bool(false)
                    || is_function()
                    || self
                        .graph
                        .object(value)
                        .is_some_and(|labels| labels.iter().all(|(_, label)| label.is_string()))
            }
            Kind::Labels => is_object(),
            Kind::Component => {
                value.is_string()
                    || value.is_null()
                    || value == &Value::Bool(false)
                    || self.graph.text(value, "path").is_some()
            }
            Kind::Components => is_array() || value.is_string(),
            Kind::Sort => {
                value.is_string()
                    || self
                        .graph
                        .array(value)
                        .is_some_and(|items| items.iter().all(Value::is_string))
            }
            Kind::DbName => value.is_string() || is_function(),
            Kind::Locale => value.is_string() || is_object(),
            Kind::Cors => value.is_string() || is_array() || is_object(),
            Kind::Database
            | Kind::Email
            | Kind::KeyValue
            | Kind::SmtpLogin
            | Kind::SmtpOptions
            | Kind::SmtpService
            | Kind::SmtpTransport => true,
            Kind::Present => is_object() || value == &Value::Bool(false),
            Kind::Transformers => is_array(),
            Kind::WithMetadata => value.is_boolean() || is_function(),
            Kind::Concurrency => is_function() || is_object(),
            Kind::Timezone => value.is_boolean() || is_object(),
            Kind::FilterOptions => is_function() || is_object() || is_array(),
            Kind::ProcessingOrder => {
                is_function() || is_object() || value.is_string() || is_array()
            }
            Kind::Collation | Kind::JsonSchema | Kind::MongodbClient => is_object(),
            Kind::Json
            | Kind::DefaultValue
            | Kind::Block
            | Kind::Changes(_)
            | Kind::CloudCollections
            | Kind::Collection
            | Kind::Custom
            | Kind::Each(_)
            | Kind::Editor
            | Kind::Endpoint
            | Kind::Endpoints
            | Kind::Entries(_)
            | Kind::Field
            | Kind::Global
            | Kind::Group(_)
            | Kind::Handlers(_)
            | Kind::Oauth
            | Kind::PaymentMethods
            | Kind::Plugin
            | Kind::SaveToJwt
            | Kind::Jsx
            | Kind::Sentry
            | Kind::Skip
            | Kind::Storage
            | Kind::Tools
            | Kind::Virtual => true,
        }
    }

    fn argument(
        &mut self,
        scope: &Scope,
        kind: &'static Kind,
        value: &'e Value,
        name: &str,
        path: &str,
    ) -> Option<String> {
        Some(match kind {
            Kind::Text => quote(value.as_str()?),
            Kind::Path => quote(&self.path(value.as_str()?)),
            Kind::Texts => match value {
                Value::String(text) => format!("[{}]", quote(text)),
                _ => return self.argument(scope, &Kind::List(&Kind::Text), value, name, path),
            },
            Kind::Handler(signature) => {
                if self.graph.is_function(value) {
                    self.function(scope, name, signature, value)?
                } else {
                    self.handler(scope, name, signature, value)?
                }
            }
            Kind::Bool | Kind::WithMetadata => value.as_bool()?.to_string(),
            Kind::Transformers => self.transformers(scope, value, path)?,
            Kind::Int | Kind::Count | Kind::Port => integer(value),
            Kind::Usize => format!("{value}_usize"),
            Kind::Always(_) => match value {
                Value::String(text) => format!("|_| {}", quote(text)),
                _ => format!("|_| list_of::<String>({})", json(&self.graph.json(value))),
            },
            Kind::Called(function, signature) => {
                format!(
                    "{function}({})",
                    self.function(scope, name, signature, value)?
                )
            }
            Kind::Args(parts) => {
                let mut arguments = Vec::new();
                for (key, kind) in *parts {
                    arguments.push(self.positional(scope, kind, value, key, path)?);
                }
                arguments.join(", ")
            }
            Kind::Currency => self.currency(scope, value, path)?,
            Kind::Uri => match self.graph.item(value) {
                Item::Node(
                    _,
                    Node {
                        kind: NodeKind::Other { text, .. },
                        ..
                    },
                ) => quote(text),
                _ => quote(value.as_str()?),
            },
            Kind::Milliseconds => format!("Duration::from_millis({})", integer(value)),
            Kind::Not => (!value.as_bool()?).to_string(),
            Kind::Present => value.is_object().to_string(),
            Kind::Collation => self.collation(scope, value, path)?,
            Kind::MongodbClient => self.mongodb_client(scope, value, path)?,
            Kind::Float => match integer(value).strip_suffix("_i64") {
                Some(number) => format!("{number}.0"),
                None => value.to_string(),
            },
            Kind::Json => self.plain(scope, value),
            Kind::Label => match value {
                Value::String(text) => quote(text),
                Value::Bool(_) => "Label::Hidden".into(),
                _ if self.graph.is_function(value) => {
                    format!("Label::new({})", self.function(scope, name, &LABEL, value)?)
                }
                _ => {
                    let labels: Vec<String> = self
                        .graph
                        .object(value)?
                        .iter()
                        .filter_map(|(language, label)| {
                            Some(format!("({}, {})", quote(language), quote(label.as_str()?)))
                        })
                        .collect();
                    format!("Label::languages([{}])", labels.join(", "))
                }
            },
            Kind::Component => match value {
                Value::String(text) => quote(text),
                Value::Null | Value::Bool(_) => "Component::Disabled".into(),
                _ => self.component(scope, value)?,
            },
            Kind::Sort => match value {
                Value::String(text) => quote(text),
                _ => json(&self.graph.json(value)),
            },
            Kind::DbName => match value {
                Value::String(text) => quote(text),
                _ => {
                    let function = self.function(scope, name, &DB_NAME, value)?;
                    format!("DbName::Function(SyncFunction::new({function}))")
                }
            },
            Kind::DefaultValue if self.graph.is_function(value) => {
                let function = self.function(scope, name, &DEFAULT_VALUE, value)?;
                format!("DefaultValue::function({function})")
            }
            Kind::DefaultValue => self.plain(scope, value),
            Kind::Cors => self.cors(value)?,
            Kind::List(kind) => {
                let items = self.graph.array(value)?;
                if items.is_empty() {
                    return None;
                }
                let mut texts = Vec::new();
                let mut starts = HashSet::new();
                for item in items {
                    let text = match kind {
                        Kind::Field => {
                            let expr = self.entity(scope, kind, item)?;
                            let start = match expr.is_exact {
                                true => String::new(),
                                false => expr.text.split('(').next().unwrap_or_default().into(),
                            };
                            starts.insert(start);
                            expr.text
                        }
                        _ => self.typed(scope, kind, item, name, path)?,
                    };
                    texts.push(text);
                }
                if starts.len() > 1 {
                    for text in &mut texts {
                        *text = format!("Field::from({text})");
                    }
                }
                format!("[{}]", texts.join(", "))
            }
            Kind::Map(kind) => {
                let mut entries = Vec::new();
                for (key, item) in self.graph.object(value)? {
                    if let Some(text) = self.typed(scope, kind, item, name, path) {
                        entries.push(format!("({}.to_string(), {text})", quote(key)));
                    }
                }
                if entries.is_empty() {
                    return None;
                }
                format!("[{}]", entries.join(", "))
            }
            Kind::Function(signature) => self.function(scope, name, signature, value)?,
            Kind::Shape(shape) => match self.shape(scope, shape, value, path)? {
                (_, true) if shape.new.is_empty() && shape.name != "BlockAdmin" => return None,
                (text, _) => text,
            },
            Kind::Toggle(kind) => match value {
                Value::Bool(enabled) => enabled.to_string(),
                _ => self
                    .argument_or_exact(scope, kind, value, name, path)
                    .unwrap_or_else(|| "true".into()),
            },
            Kind::Or(first, second) => {
                let kind = match self.fits(first, value) {
                    true => first,
                    false => second,
                };
                self.argument(scope, kind, value, name, path)?
            }
            Kind::Struct(shape) if matches!(shape.name, "Pagination") => {
                self.literal(scope, shape, value, path)?
            }
            _ => self.exact(scope, kind, value, name, path)?,
        })
    }

    fn argument_or_exact(
        &mut self,
        scope: &Scope,
        kind: &'static Kind,
        value: &'e Value,
        name: &str,
        path: &str,
    ) -> Option<String> {
        match kind {
            Kind::List(_) => self.exact(scope, kind, value, name, path),
            _ => self.argument(scope, kind, value, name, path),
        }
    }

    fn typed(
        &mut self,
        scope: &Scope,
        kind: &'static Kind,
        value: &'e Value,
        name: &str,
        path: &str,
    ) -> Option<String> {
        match kind {
            Kind::Component => {
                let text = self.argument(scope, kind, value, name, path)?;
                Some(match text.starts_with('"') {
                    true => format!("Component::from({text})"),
                    false => text,
                })
            }
            Kind::Function(signature) => {
                let function = self.function(scope, name, signature, value)?;
                Some(match signature.is_sync {
                    true => format!("SyncFunction::new({function})"),
                    false => format!("Function::<_, {}>::new({function})", signature.output),
                })
            }
            Kind::Shape(shape) => Some(self.shape(scope, shape, value, path)?.0),
            Kind::Args(_) => {
                let arguments = self.argument(scope, kind, value, name, path)?;
                Some(format!("({arguments})"))
            }
            Kind::Text => Some(quote(value.as_str()?)),
            _ => self.exact(scope, kind, value, name, path),
        }
    }

    fn exact(
        &mut self,
        scope: &Scope,
        kind: &'static Kind,
        value: &'e Value,
        name: &str,
        path: &str,
    ) -> Option<String> {
        Some(match kind {
            Kind::Text | Kind::Path | Kind::Sort | Kind::Cors => {
                format!("{}.into()", self.argument(scope, kind, value, name, path)?)
            }
            Kind::Label | Kind::Component | Kind::DbName => {
                let text = self.argument(scope, kind, value, name, path)?;
                match text.starts_with('"') {
                    true => format!("{text}.into()"),
                    false => text,
                }
            }
            Kind::Float => match value.as_f64()? {
                number if number.fract() == 0.0 => format!("{number}.0"),
                number => number.to_string(),
            },
            Kind::Json => match value {
                Value::Null => "Value::Null".into(),
                _ => format!("json!({})", self.json(scope, value)),
            },
            Kind::Document => format!("document! {}", self.json(scope, value)),
            Kind::Select => format!("Select(document! {})", self.json(scope, value)),
            Kind::Where => filter(&self.graph.json(value)),
            Kind::Labels => {
                let label = |this: &mut Self, key: &str| {
                    let label = this.graph.get(value, key).unwrap_or(&Value::Null);
                    match label.is_null() {
                        true => None,
                        false => this.argument(scope, &Kind::Label, label, key, path),
                    }
                    .unwrap_or_else(|| "\"\"".into())
                };
                let singular = label(self, "singular");
                let plural = label(self, "plural");
                format!("Labels::new({singular}, {plural})")
            }
            Kind::Components if value.is_string() => {
                format!("vec![{}.into()]", quote(value.as_str()?))
            }
            Kind::Components => {
                let mut texts = Vec::new();
                for item in self.graph.array(value)? {
                    texts.push(self.exact(scope, &Kind::Component, item, name, path)?);
                }
                format!("vec![{}]", texts.join(", "))
            }
            Kind::List(Kind::Field) => {
                let items: Vec<&'e Value> = self.graph.array(value)?.iter().collect();
                self.vector(scope, Entity::Fields, &items)
            }
            Kind::List(kind) => {
                let mut texts = Vec::new();
                for item in self.graph.array(value)? {
                    texts.push(self.exact(scope, kind, item, name, path)?);
                }
                format!("vec![{}]", texts.join(", "))
            }
            Kind::Map(_) => {
                let text = self.argument(scope, kind, value, name, path)?;
                format!("{text}.into()")
            }
            Kind::Struct(shape) => self.literal(scope, shape, value, path)?,
            Kind::Shape(shape) => self.shape(scope, shape, value, path)?.0,
            Kind::Toggle(kind) => match value {
                Value::Bool(enabled) => format!("{enabled}.into()"),
                _ => format!("{}.into()", self.exact(scope, kind, value, name, path)?),
            },
            Kind::Maybe(kind) => {
                format!("Some({})", self.exact(scope, kind, value, name, path)?)
            }
            Kind::Or(first, second) => {
                let kind = match self.fits(first, value) {
                    true => first,
                    false => second,
                };
                self.exact(scope, kind, value, name, path)?
            }
            Kind::Variant(variant, kind) => {
                format!("{variant}({})", self.exact(scope, kind, value, name, path)?)
            }
            Kind::Enumeration(name, options) => {
                let text = option_text(value);
                let (_, variant) = options.iter().find(|(option, _)| *option == text)?;
                format!("{name}::{variant}")
            }
            Kind::Function(signature) => {
                let function = self.function(scope, name, signature, value)?;
                match signature.is_sync {
                    true => format!("SyncFunction::new({function})"),
                    false => format!("Function::new({function})"),
                }
            }
            Kind::Locale => match value {
                Value::String(code) => format!("{}.into()", quote(code)),
                _ => self.locale(scope, value)?,
            },
            Kind::Concurrency => self.concurrency(scope, value)?,
            Kind::Timezone => match value {
                Value::Bool(enabled) => format!("Timezone::Enabled({enabled})"),
                _ => {
                    let (config, _) = self.shape(scope, &TIMEZONE, value, path)?;
                    format!("Timezone::Config(Box::new({config}))")
                }
            },
            Kind::Languages => {
                let languages: Vec<String> = self
                    .graph
                    .object(value)?
                    .iter()
                    .map(|(code, _)| format!("languages::{}()", snake(code)))
                    .collect();
                format!("[{}].into()", languages.join(", "))
            }
            Kind::FilterOptions => self.filter_options(scope, value)?,
            Kind::ProcessingOrder => self.processing_order(scope, value)?,
            Kind::JsonSchema => self.literal(scope, &JSON_SCHEMA_OPTIONS, value, path)?,
            Kind::Bool | Kind::Currency | Kind::Int | Kind::DefaultValue => {
                self.argument(scope, kind, value, name, path)?
            }
            _ => return None,
        })
    }

    fn plain(&mut self, scope: &Scope, value: &'e Value) -> String {
        match value {
            Value::Null => "Value::Null".into(),
            Value::String(text) => quote(text),
            Value::Bool(boolean) => boolean.to_string(),
            Value::Number(_) => integer(value),
            _ => {
                if let Item::Node(index, node) = self.graph.item(value)
                    && let Some(site) = node.site
                    && self.project.binding(site).is_some()
                    && json(&self.graph.json(value)).lines().count() > 8
                    && let Some(call) = self.named(scope, Entity::Json, index, |this, scope| {
                        Some(format!("json!({})", this.json(scope, value)))
                    })
                {
                    return call;
                }
                format!("json!({})", self.json(scope, value))
            }
        }
    }

    fn json(&mut self, scope: &Scope, value: &'e Value) -> String {
        let mut data = self.graph.json(value);
        self.fill_conditions(value, &mut data);
        let mut codes = Vec::new();
        self.fill_environment(scope, value, &mut data, &mut codes);
        if contains_function(&data) {
            self.leave(scope, value, "a function in data", "", "is not ported");
        }
        let mut text = json(&data);
        for (at, code) in codes.iter().enumerate() {
            text = text.replace(&quote(&environment::token(at)), &formatted(code));
        }
        text
    }

    fn fill_conditions(&self, value: &Value, data: &mut Value) {
        for (name, item) in self.graph.object(value).unwrap_or_default() {
            let Some(data) = data.get_mut(name) else {
                continue;
            };
            let answer = match self.graph.item(item) {
                Item::Node(_, node) if name == "condition" => node
                    .site
                    .and_then(|site| self.project.text(site).strip_prefix("() => "))
                    .and_then(|answer| answer.parse::<bool>().ok()),
                _ => None,
            };
            match answer {
                Some(answer) => *data = answer.into(),
                None => self.fill_conditions(item, data),
            }
        }
    }

    fn path(&self, text: &str) -> String {
        let place = self.project.place_from(&self.folder, Path::new(text));
        place.unwrap_or_else(|| text.into())
    }

    fn component(&mut self, scope: &Scope, value: &'e Value) -> Option<String> {
        let path = quote(self.graph.text(value, "path")?);
        let mut fields = Vec::new();
        for (name, item) in self.graph.object(value)? {
            match name.as_str() {
                "path" => {}
                "exportName" => {
                    fields.push(format!(
                        "export_name: Some({}.into())",
                        quote(item.as_str()?)
                    ));
                }
                "clientProps" => {
                    let props = self.json(scope, item);
                    fields.push(format!("client_props: Some(document! {props})"));
                }
                "serverProps" => {
                    let props = self.json(scope, item);
                    fields.push(format!("server_props: Some(document! {props})"));
                }
                _ => self.leave(
                    scope,
                    value,
                    &join("component", name),
                    name,
                    "has no counterpart yet",
                ),
            }
        }
        if let [field] = fields.as_slice()
            && let Some(props) = field.strip_prefix("client_props: Some(")
        {
            let props = props.strip_suffix(')')?;
            return Some(format!("Component::with_props({path}, {props})"));
        }
        if fields.is_empty() {
            return Some(path);
        }
        Some(format!(
            "Component::from(ComponentConfig {{ path: {path}.into(), {}, ..ComponentConfig::default() }})",
            fields.join(", ")
        ))
    }

    fn cors(&self, value: &Value) -> Option<String> {
        if let Some(text) = value.as_str() {
            return Some(quote(text));
        }
        if self.graph.array(value).is_some() {
            return Some(json(&self.graph.json(value)));
        }
        let strings = |list: &[Value]| -> Vec<String> {
            list.iter()
                .filter_map(|text| Some(format!("{}.into()", quote(text.as_str()?))))
                .collect()
        };
        let origins = match self.graph.get(value, "origins") {
            Some(Value::String(_)) => "Origins::All".into(),
            Some(list) => format!(
                "Origins::List(vec![{}])",
                strings(self.graph.array(list)?).join(", ")
            ),
            None => "Origins::List(Vec::new())".into(),
        };
        let headers = self
            .graph
            .get(value, "headers")
            .and_then(|headers| self.graph.array(headers))
            .map(strings)
            .unwrap_or_default();
        Some(format!(
            "Cors {{ origins: {origins}, headers: vec![{}] }}",
            headers.join(", ")
        ))
    }

    fn locale(&mut self, scope: &Scope, value: &'e Value) -> Option<String> {
        let code = self.graph.text(value, "code")?;
        let label = match self.graph.get(value, "label") {
            Some(label) if self.fits(&Kind::Label, label) => {
                self.argument(scope, &Kind::Label, label, "label", "locale.label")?
            }
            _ => quote(code),
        };
        let mut out = format!("LocaleConfig::new({}, {label})", quote(code));
        for (name, item) in self.graph.object(value)? {
            match (name.as_str(), item) {
                ("code" | "label", _) | (_, Value::Null) => {}
                ("fallbackLocale", Value::String(text)) => {
                    out.push_str(&format!(".fallback_locale([{}])", quote(text)));
                }
                ("fallbackLocale", _) if self.graph.array(item).is_some() => {
                    out.push_str(&format!(
                        ".fallback_locale({})",
                        json(&self.graph.json(item))
                    ));
                }
                ("rtl", Value::Bool(rtl)) => out.push_str(&format!(".rtl({rtl})")),
                _ => self.leave(
                    scope,
                    value,
                    &join("locale", name),
                    name,
                    "has no counterpart yet",
                ),
            }
        }
        Some(out)
    }

    fn concurrency(&mut self, scope: &Scope, value: &'e Value) -> Option<String> {
        let signature = &shapes::CONCURRENCY;
        if self.graph.is_function(value) {
            let key = self.function(scope, "concurrency", signature, value)?;
            return Some(format!("Concurrency::new({key})"));
        }
        let key = self.graph.get(value, "key")?;
        let key = self.function(scope, "concurrency", signature, key)?;
        let flag = |name| self.graph.get(value, name).and_then(Value::as_bool);
        let flags: Vec<String> = ["exclusive", "supersedes"]
            .into_iter()
            .filter_map(|name| Some(format!("{name}: {}", flag(name)?)))
            .collect();
        Some(match flags.as_slice() {
            [] => format!("Concurrency::new({key})"),
            [_, _] => format!(
                "Concurrency {{ key: SyncFunction::new({key}), {} }}",
                flags.join(", ")
            ),
            _ => format!(
                "Concurrency {{ {}, ..Concurrency::new({key}) }}",
                flags.join(", ")
            ),
        })
    }

    fn filter_options(&mut self, scope: &Scope, value: &'e Value) -> Option<String> {
        let name = "filter_options";
        let kind = scope.filter;
        let is_function = self.graph.is_function(value);
        Some(match kind {
            FilterKind::Select => self.function(scope, name, &FILTER_SELECT, value)?,
            FilterKind::Blocks if is_function => {
                let function = self.function(scope, name, &FILTER_BLOCKS, value)?;
                format!("BlocksFilter::Function(Function::new({function}))")
            }
            FilterKind::Blocks => {
                let slugs: Vec<String> = self
                    .graph
                    .array(value)?
                    .iter()
                    .filter_map(|slug| Some(format!("{}.into()", quote(slug.as_str()?))))
                    .collect();
                format!("BlocksFilter::Slugs(vec![{}])", slugs.join(", "))
            }
            FilterKind::Relation if is_function => {
                let function = self.function(scope, name, &FILTER_OPTIONS, value)?;
                format!("FilterOptions::function({function})")
            }
            FilterKind::Relation => filter(&self.graph.json(value)),
        })
    }

    fn processing_order(&mut self, scope: &Scope, value: &'e Value) -> Option<String> {
        if self.graph.is_function(value) {
            let function = self.function(scope, "processing_order", &shapes::JOB_ORDER, value)?;
            return Some(format!(
                "ProcessingOrder::Function(Function::new({function}))"
            ));
        }
        if self.graph.object(value).is_none() {
            let sort = self.argument(scope, &Kind::Sort, value, "", "")?;
            return Some(format!("ProcessingOrder::Sort({sort}.into())"));
        }
        let default = match self.graph.get(value, "default") {
            Some(sort) => {
                let sort = self.argument(scope, &Kind::Sort, sort, "", "")?;
                format!("Some({sort}.into())")
            }
            None => "None".into(),
        };
        let mut queues = Vec::new();
        if let Some(entries) = self
            .graph
            .get(value, "queues")
            .and_then(|queues| self.graph.object(queues))
        {
            for (queue, sort) in entries {
                let sort = self.argument(scope, &Kind::Sort, sort, "", "")?;
                queues.push(format!("({}.into(), {sort}.into())", quote(queue)));
            }
        }
        Some(format!(
            "ProcessingOrder::Queues {{ default: {default}, queues: [{}].into() }}",
            queues.join(", ")
        ))
    }

    fn function(
        &mut self,
        scope: &Scope,
        name: &str,
        signature: &'static Signature,
        value: &'e Value,
    ) -> Option<String> {
        let Item::Node(index, node) = self.graph.item(value) else {
            self.leave(scope, value, name, "", "is not a function");
            return None;
        };
        if !matches!(node.kind, NodeKind::Function { .. }) {
            self.leave(scope, value, name, "", "is not a function");
            return None;
        }
        let key = node
            .site
            .map_or(FunctionKey::Node(index), FunctionKey::Site);
        Some(self.function_of(scope, name, signature, node, key))
    }

    fn function_of(
        &mut self,
        scope: &Scope,
        name: &str,
        signature: &'static Signature,
        node: &Node,
        key: FunctionKey,
    ) -> String {
        if let Some(site) = node.site
            && let Some(closure) = closure::convert(self.project, site, signature)
        {
            self.count(node, true);
            return closure;
        }
        let closure =
            closure::label(node, signature).or_else(|| closure::default_validator(node, signature));
        if let Some(closure) = closure {
            self.count(node, true);
            return closure;
        }
        let binding = node
            .site
            .and_then(|site| self.project.binding(site))
            .filter(|binding| binding.name != "default")
            .map(|binding| snake(&binding.name));
        let is_positional = name == "preview" || name.ends_with("_pushes");
        if let Some(site) = node.site {
            let Site { file, span, .. } = self.project.sites[site];
            self.settle(file, span);
        }
        let checked = self.checked.take();
        let mut translated = translate(
            self.project,
            self.graph,
            node,
            signature,
            is_positional,
            checked,
        );
        let mut used = Vec::new();
        if let Ok(function) = &mut translated {
            self.add_states(&function.states);
            function.body = self.with_constants(&function.body, &mut used);
            function.body = self.with_helpers(&function.body, &function.helpers);
        }
        let body = translated
            .as_ref()
            .map_or(String::new(), |function| function.body.clone());
        let closure = translated
            .as_ref()
            .ok()
            .filter(|_| binding.is_none())
            .and_then(|function| function.closure(signature.args));
        let id = (key, signature.args, signature.output, body);
        if let Some((module, name)) = self.functions.get(&id) {
            return match closure {
                Some(closure) if !self.is_edited(*module, name) => closure,
                _ => reference(*module, name),
            };
        }
        self.count(node, translated.is_ok());
        let (module, at, location, original) = match node.site {
            Some(site) => {
                let place = self.project.sites[site];
                (
                    self.module_of(place.file),
                    place.span.start,
                    self.project.location(site),
                    Some(self.project.text(site).to_string()),
                )
            }
            None => {
                let origin = node.call.as_ref().map(|call| self.callee(call.site));
                let NodeKind::Function {
                    source, name: own, ..
                } = &node.kind
                else {
                    return String::new();
                };
                (
                    scope.module,
                    scope.at,
                    origin.unwrap_or_else(|| format!("{own} of a package")),
                    source.clone(),
                )
            }
        };
        let mut candidates: Vec<String> = Vec::new();
        candidates.extend(binding);
        match (&scope.entity, &scope.field) {
            (entity, Some(field)) => {
                candidates.push(format!("{field}_{name}"));
                candidates.extend(entity.as_ref().map(|own| format!("{own}_{field}_{name}")));
            }
            (Some(entity), None) => candidates.push(format!("{entity}_{name}")),
            (None, None) => {
                candidates.extend(scope.job.as_ref().map(|job| format!("{job}_{name}")));
                candidates.push(name.into());
            }
        }
        let name = self.modules[module].name(&candidates);
        if let Some(closure) = closure
            && !self.is_edited(module, &name)
        {
            self.keep_constants(&used, None);
            self.functions.insert(id, (module, name));
            return closure;
        }
        match translated {
            Ok(function) => {
                let text = self.edited_text(module, &name).map(String::from);
                self.keep_constants(&used, text.as_deref());
                self.modules[module].add(Definition {
                    name: name.clone(),
                    at,
                    notes: Vec::new(),
                    original: None,
                    signature: match function.output.as_str() {
                        "()" => format!("({}: {})", function.parameter, signature.args),
                        output => {
                            format!("({}: {}) -> {output}", function.parameter, signature.args)
                        }
                    },
                    body: function.body,
                    is_async: function.waits,
                    is_public: false,
                });
            }
            Err(reason) => {
                let is_new = !self.is_edited(module, &name);
                self.stub(module, at, name.clone(), location, original, signature);
                if is_new && let Some(left) = self.left.last_mut() {
                    left.blockers = blockers(
                        self.project,
                        self.graph,
                        node,
                        signature,
                        is_positional,
                        checked,
                        reason,
                    )
                    .into_iter()
                    .map(|own| Blocker {
                        reason: own.to_string(),
                        location: own
                            .place
                            .map(|(file, span)| self.project.line(file, span.start)),
                        what: own.text,
                    })
                    .collect();
                }
            }
        }
        let call = reference(module, &name);
        self.functions.insert(id, (module, name));
        call
    }

    fn with_constants(&mut self, body: &str, used: &mut Vec<(ModuleId, String)>) -> String {
        let mut body = body.to_string();
        for (call, constant) in constants(&body) {
            let (module, name) = self.constant(constant);
            body = body.replace(&call, &format!("{}()", reference(module, &name)));
            used.push((module, name));
        }
        let locks = self.states.keys().filter(|lock| mentions(&body, lock));
        for lock in locks.cloned().collect::<Vec<_>>() {
            let (module, name) = self.lock(&lock);
            body = replaced(&body, &lock, &reference(module, &name));
            used.push((module, name));
        }
        body
    }

    fn add_states(&mut self, states: &[State]) {
        let states = states.iter().cloned();
        self.states
            .extend(states.map(|state| (state.lock.clone(), state)));
    }

    fn lock(&mut self, lock: &str) -> (ModuleId, String) {
        if let Some(found) = self.locks.get(lock) {
            return found.clone();
        }
        let state = self.states[lock].clone();
        let scoping = self.project.files[state.file].semantic.scoping();
        let own = snake(scoping.symbol_name(state.symbol));
        let at = scoping.symbol_span(state.symbol).start;
        let module = self.module_of(state.file);
        let name = self.modules[module].name(&[format!("lock_{own}")]);
        self.pending.push((
            (module, name.clone()),
            Definition {
                name: name.clone(),
                at,
                notes: Vec::new(),
                original: None,
                signature: format!("() -> Held<{}>", state.kind),
                body: format!(
                    "static {0}: Shared<{1}> = Shared::new({2});\n{0}.lock()",
                    own.to_uppercase(),
                    state.kind,
                    state.start
                ),
                is_async: false,
                is_public: false,
            },
        ));
        self.locks.insert(lock.into(), (module, name.clone()));
        (module, name)
    }

    fn with_helpers(&mut self, body: &str, helpers: &[Helper]) -> String {
        let mut body = body.to_string();
        for helper in helpers {
            if mentions(&body, &helper.token) {
                let token = self.helper(helper, helpers);
                body = replaced(&body, &helper.token, &token);
            }
        }
        body
    }

    fn helper(&mut self, helper: &Helper, helpers: &[Helper]) -> String {
        let module = self.module_of(helper.file);
        let key = (helper.file, helper.at, with_called(helper, helpers));
        let known = self.helpers.iter().position(|own| own.key == key);
        let at = known.unwrap_or(self.helpers.len());
        let token = reference(module, &format!("{SHARED}{at}"));
        if known.is_none() {
            self.helpers.push(Shared {
                key,
                module,
                name: snake(&helper.name),
                definition: Definition {
                    name: format!("{SHARED}{at}"),
                    at: helper.at,
                    notes: Vec::new(),
                    original: None,
                    signature: helper.signature.clone(),
                    body: String::new(),
                    is_async: helper.is_async,
                    is_public: false,
                },
                constants: Vec::new(),
            });
            let mut constants = Vec::new();
            let body = self.with_constants(&helper.body, &mut constants);
            self.helpers[at].definition.body = self.with_helpers(&body, helpers);
            self.helpers[at].constants = constants;
        }
        token
    }

    fn add_helpers(&mut self) {
        let mut names = Vec::new();
        for at in 0..self.helpers.len() {
            let shared = &self.helpers[at];
            let (module, name) = (shared.module, shared.name.clone());
            names.push(self.modules[module].name(&[name]));
        }
        let mut needed = vec![false; names.len()];
        let mut texts: Vec<(String, bool)> = Vec::new();
        for (id, module) in self.modules.iter().enumerate() {
            for definition in &module.definitions {
                texts.push(match self.edited_text(id, &definition.name) {
                    Some(text) => (text.into(), true),
                    None => (definition.body.clone(), false),
                });
            }
        }
        while let Some((text, is_edited)) = texts.pop() {
            for (at, shared) in self.helpers.iter().enumerate() {
                let is_used = match is_edited {
                    true => mentions(&text, &names[at]),
                    false => mentions(&text, &format!("{SHARED}{at}")),
                };
                if !needed[at] && is_used {
                    needed[at] = true;
                    texts.push(match self.edited_text(shared.module, &names[at]) {
                        Some(text) => (text.into(), true),
                        None => (shared.definition.body.clone(), false),
                    });
                }
            }
        }
        for (at, shared) in std::mem::take(&mut self.helpers).into_iter().enumerate() {
            if needed[at] {
                let text = self
                    .edited_text(shared.module, &names[at])
                    .map(String::from);
                self.keep_constants(&shared.constants, text.as_deref());
                self.modules[shared.module].add(shared.definition);
            }
        }
        for module in &mut self.modules {
            for definition in &mut module.definitions {
                for text in [&mut definition.name, &mut definition.body] {
                    if text.contains(SHARED) {
                        for (at, name) in names.iter().enumerate() {
                            *text = replaced(text, &format!("{SHARED}{at}"), name);
                        }
                    }
                }
            }
        }
    }

    fn is_edited(&self, module: ModuleId, name: &str) -> bool {
        self.edited_text(module, name).is_some()
    }

    fn edited_text(&self, module: ModuleId, name: &str) -> Option<&str> {
        let path = self.modules[module].path.join("/");
        self.edited.get(&path)?.get(name).map(String::as_str)
    }

    fn constant(&mut self, constant: Constant) -> (ModuleId, String) {
        if let Some(found) = self.constants.get(&constant) {
            return found.clone();
        }
        let file = &self.project.files[constant.file];
        let scoping = file.semantic.scoping();
        let (name, at) = match constant.symbol {
            Some(symbol) => (
                scoping.symbol_name(symbol).to_string(),
                scoping.symbol_span(symbol).start,
            ),
            None => {
                let path = file.name.rsplit('/').next().unwrap_or_default();
                (path.split('.').next().unwrap_or_default().into(), 0)
            }
        };
        let value = serde_json::json!({ "$": constant.index });
        let schema = self.graph.nodes[constant.index].schema.as_ref();
        let own = schema.and_then(|_| self.schema_name(&constant, &value));
        let (name, at, file) = own.unwrap_or((name, at, constant.file));
        let module = self.module_of(file);
        let name = self.modules[module].name(&[snake(&name)]);
        let own = (module, name.clone());
        let checked = constant.symbol.and_then(|symbol| {
            checked_environment(self.project, self.graph, constant.file, symbol)
        });
        let (kind, code) = match (schema, self.graph.collection(&value)) {
            _ if checked.is_some() => {
                let mut used = Vec::new();
                let (code, _) = checked.unwrap_or_default();
                for guard in environment_guards(self.project, constant.file) {
                    self.settle(constant.file, guard);
                }
                let code = self.with_constants(&code, &mut used);
                self.keep_constants(&used, None);
                ("Value", code)
            }
            (Some(schema), _) => {
                self.constants.insert(constant, own);
                ("Schema", self.schema(module, at, &name, schema))
            }
            (None, Some((kind, items))) => (kind, format!("{kind}::new({})", value_code(&items))),
            (None, None) => {
                let value = self.graph.plain(&value, 0).unwrap_or_default();
                ("Value", value_code(&value))
            }
        };
        let build = match code.strip_suffix("()").filter(|own| is_path(own)) {
            Some(function) => function.into(),
            None => format!("|| {code}"),
        };
        self.pending.push((
            (module, name.clone()),
            Definition {
                name: name.clone(),
                at,
                notes: Vec::new(),
                original: None,
                signature: format!("() -> &'static {kind}"),
                body: format!(
                    "static {0}: LazyLock<{kind}> = LazyLock::new({build});\n&{0}",
                    name.to_uppercase()
                ),
                is_async: false,
                is_public: false,
            },
        ));
        self.constants.insert(constant, (module, name.clone()));
        (module, name)
    }

    fn keep_constants(&mut self, used: &[(ModuleId, String)], text: Option<&str>) {
        for (module, name) in used {
            if text.is_none_or(|text| text.contains(&format!("{name}()")))
                && let Some(at) = self
                    .pending
                    .iter()
                    .position(|(own, _)| own == &(*module, name.clone()))
            {
                let (_, definition) = self.pending.remove(at);
                self.modules[*module].add(definition);
            }
        }
    }

    fn count(&mut self, node: &Node, is_converted: bool) {
        let is_short = self.is_short(node);
        self.counts.functions += 1;
        self.counts.converted_functions += usize::from(is_converted);
        self.counts.short_functions += usize::from(is_short);
        self.counts.converted_short_functions += usize::from(is_short && is_converted);
    }

    fn is_short(&self, node: &Node) -> bool {
        let (Some(site), NodeKind::Function { environment, .. }) = (node.site, &node.kind) else {
            return false;
        };
        let text = self.project.text(site);
        let uses_package = environment.iter().any(|(_, value)| {
            matches!(self.graph.item(value), Item::Node(_, node) if node.site.is_none()
                && matches!(node.kind, NodeKind::Function { .. }))
        });
        text.lines().count() <= SHORT_LINES
            && !uses_package
            && !["await ", "payload.", ".then("]
                .iter()
                .any(|word| text.contains(word))
    }

    fn handler(
        &mut self,
        scope: &Scope,
        name: &str,
        signature: &'static Signature,
        value: &'e Value,
    ) -> Option<String> {
        if let Some((file, export)) = value.as_str().and_then(|path| path.split_once('#'))
            && let Some(file) = self.project.file(Path::new(file))
            && let Some(site) = self.project.function(file, export)
        {
            let node = Node {
                changes: None,
                place: None,
                schema: None,
                kind: NodeKind::Function {
                    name: export.into(),
                    source: None,
                    environment: Vec::new(),
                    properties: Vec::new(),
                },
                site: Some(site),
                call: None,
                result: None,
            };
            let key = FunctionKey::Site(site);
            return Some(self.function_of(scope, name, signature, &node, key));
        }
        let (location, original) = match (value.as_str(), self.graph.item(value)) {
            (Some(path), _) => {
                let file = path.split('#').next().unwrap_or_default();
                (self.path(path), std::fs::read_to_string(file).ok())
            }
            (
                None,
                Item::Node(
                    _,
                    Node {
                        site: Some(site), ..
                    },
                ),
            ) => (
                self.project.location(*site),
                Some(self.project.text(*site).to_string()),
            ),
            _ => return None,
        };
        let candidates: Vec<String> = match &scope.job {
            Some(job) => vec![format!("{job}_{name}")],
            None => vec![name.into()],
        };
        let key = (location.clone(), signature.args);
        if let Some((module, own)) = self.handlers.get(&key) {
            return Some(reference(*module, own));
        }
        self.counts.functions += 1;
        let own = self.modules[scope.module].name(&candidates);
        self.stub(
            scope.module,
            scope.at,
            own.clone(),
            location,
            original,
            signature,
        );
        let call = reference(scope.module, &own);
        self.handlers.insert(key, (scope.module, own));
        Some(call)
    }

    fn stub(
        &mut self,
        module: ModuleId,
        at: u32,
        name: String,
        location: String,
        original: Option<String>,
        signature: &'static Signature,
    ) {
        let body = match signature.fallback {
            Some(fallback) => fallback.into(),
            None => format!("Err(Error::not_implemented({}))", quote(&location)),
        };
        let argument = match signature.fallback {
            Some(fallback) if fallback.contains("args") => "args",
            _ => "_",
        };
        let output = match signature.is_sync {
            true => signature.output.to_string(),
            false => format!("Result<{}>", signature.output),
        };
        match self.is_edited(module, &name) {
            true => self.counts.functions_by_hand += 1,
            false => self.leave_at(module, &name, &location, "needs to be written by hand"),
        }
        self.modules[module].add(Definition {
            name,
            at,
            notes: vec![location],
            original,
            signature: format!("({argument}: {}) -> {output}", signature.args),
            body,
            is_async: false,
            is_public: false,
        });
    }

    fn callee(&self, site: SiteId) -> String {
        match self.project.kind(site) {
            AstKind::CallExpression(call) => call
                .callee
                .span()
                .source_text(self.project.files[self.project.sites[site].file].source)
                .into(),
            _ => "a call".into(),
        }
    }

    fn property(&self, parent: &Value, name: &str) -> Option<(FileId, u32, &'a Expression<'a>)> {
        let Item::Node(
            _,
            Node {
                site: Some(site), ..
            },
        ) = self.graph.item(parent)
        else {
            return None;
        };
        let AstKind::ObjectExpression(object) = self.project.kind(*site) else {
            return None;
        };
        object.properties.iter().rev().find_map(|property| {
            let ObjectPropertyKind::ObjectProperty(property) = property else {
                return None;
            };
            (key(&property.key)? == name).then_some((
                self.project.sites[*site].file,
                property.span.start,
                &property.value,
            ))
        })
    }

    fn leave(
        &mut self,
        scope: &Scope,
        parent: &'e Value,
        what: &str,
        name: &str,
        reason: &'static str,
    ) {
        let location = match self.property(parent, name) {
            Some((file, start, _)) => self.project.line(file, start),
            None => match self.graph.item(parent) {
                Item::Node(
                    _,
                    Node {
                        site: Some(site), ..
                    },
                ) => self.project.location(*site),
                Item::Node(
                    _,
                    Node {
                        call: Some(call), ..
                    },
                ) => self.project.location(call.site),
                _ => String::new(),
            },
        };
        let call = self
            .graph
            .get(parent, name)
            .and_then(|value| match self.graph.item(value) {
                Item::Node(
                    _,
                    Node {
                        call: Some(call), ..
                    },
                ) => Some(self.callee(call.site)),
                _ => None,
            });
        let what = match call {
            Some(call) => format!("{what} ({call})"),
            None => what.into(),
        };
        self.note(scope, what, location, reason);
    }

    fn leave_value(
        &mut self,
        scope: &Scope,
        value: &'e Value,
        parent: &'e Value,
        what: &str,
        reason: &'static str,
    ) {
        match self.graph.item(value) {
            Item::Node(
                _,
                Node {
                    call: Some(call), ..
                },
            ) => {
                let what = format!("{what} ({})", self.callee(call.site));
                let location = self.project.location(call.site);
                self.note(scope, what, location, reason);
            }
            Item::Node(
                _,
                Node {
                    site: Some(site), ..
                },
            ) => {
                let location = self.project.location(*site);
                self.note(scope, what.into(), location, reason);
            }
            _ => self.leave(scope, parent, what, "", reason),
        }
    }

    fn note(&mut self, scope: &Scope, what: String, location: String, reason: &'static str) {
        let place = match &scope.field {
            Some(field) => format!("{field}: {what}"),
            None => what,
        };
        if let Some(notes) = self.notes.last_mut() {
            let note = format!("{place}, {location}");
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
        self.leave_at(scope.module, &place, &location, reason);
    }

    fn leave_at(&mut self, module: ModuleId, what: &str, location: &str, reason: &'static str) {
        self.left.push(Left {
            what: what.into(),
            location: location.into(),
            reason,
            detail: None,
            blockers: Vec::new(),
            file: self.modules[module].path.join("/"),
        });
    }
}

enum Segment<'e> {
    Items(Vec<&'e Value>),
    Named(&'e Value),
}

#[derive(Clone, Copy, Debug)]
enum FilterKind {
    Blocks,
    Relation,
    Select,
}

fn not_ported(notes: &[String], names: &[&str]) -> String {
    let protects = |note: &&String| {
        let name = note.split(['.', ',', ' ']).next();
        name.is_some_and(|name| names.contains(&name))
    };
    let notes: Vec<String> = notes
        .iter()
        .filter(protects)
        .map(|own| quote(own))
        .collect();
    match notes.is_empty() {
        true => String::new(),
        false => format!("\n.not_ported([{}])", notes.join(", ")),
    }
}

fn entity_of(kind: &Kind) -> Option<Entity> {
    Some(match kind {
        Kind::Block => Entity::Block,
        Kind::Collection => Entity::Collection,
        Kind::Endpoint => Entity::Endpoint,
        Kind::Field => Entity::Field,
        Kind::Global => Entity::Global,
        _ => return None,
    })
}

fn call(module: ModuleId, name: &str) -> String {
    format!("{}()", reference(module, name))
}

fn with_called(helper: &Helper, helpers: &[Helper]) -> String {
    let mut all = vec![helper];
    let mut at = 0;
    while let Some(own) = all.get(at) {
        at += 1;
        let called = helpers
            .iter()
            .filter(|other| mentions(&own.body, &other.token));
        for other in called.collect::<Vec<_>>() {
            if !all.iter().any(|known| known.token == other.token) {
                all.push(other);
            }
        }
    }
    let texts = all
        .iter()
        .map(|own| [own.signature.as_str(), &own.body].join("\n"));
    texts.collect::<Vec<_>>().join("\n")
}

fn reference(module: ModuleId, name: &str) -> String {
    format!("\u{e000}{module}\u{e001}{name}")
}

fn is_path(code: &str) -> bool {
    code.chars()
        .all(|own| own.is_ascii_alphanumeric() || matches!(own, '_' | ':'))
}

fn takes_null(kind: &Kind) -> bool {
    matches!(kind, Kind::DefaultValue)
}

fn wrap(kind: &Kind, text: String) -> String {
    match kind {
        Kind::Maybe(_) => format!("Some({text})"),
        Kind::Or(Kind::Variant(variant, Kind::Text), _) => format!("{variant}({text})"),
        _ => text,
    }
}

fn join(owner: &str, name: &str) -> String {
    match owner {
        "" => name.into(),
        _ => format!("{owner}.{name}"),
    }
}

fn option_text(value: &Value) -> String {
    value.as_str().map_or(value.to_string(), String::from)
}

fn has_children(graph: &Graph, field: &Value) -> bool {
    ["fields", "blocks", "tabs"]
        .iter()
        .any(|key| graph.get(field, key).is_some())
}

fn contains_function(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(contains_function),
        Value::Object(object) => {
            object.contains_key("$function") || object.values().any(contains_function)
        }
        _ => false,
    }
}

pub fn filter(value: &Value) -> String {
    let Value::Object(object) = value else {
        return "Where::default()".into();
    };
    let general = || format!("Where::from(document! {})", json(value));
    let mut entries = object.iter();
    let (Some((path, constraint)), None) = (entries.next(), entries.next()) else {
        return general();
    };
    match constraint {
        Value::Array(filters) => {
            let filters: Vec<String> = filters.iter().map(filter).collect();
            match path.to_ascii_lowercase().as_str() {
                "and" => format!("Where::all_of([{}])", filters.join(", ")),
                "or" => format!("Where::any_of([{}])", filters.join(", ")),
                _ => general(),
            }
        }
        Value::Object(operators) if operators.len() == 1 => {
            let Some((operator, operand)) = operators.iter().next() else {
                return general();
            };
            let method = match operator.as_str() {
                "in" => "is_in",
                "equals" | "contains" | "not_equals" | "all" | "not_in" | "exists"
                | "greater_than" | "greater_than_equal" | "less_than" | "less_than_equal"
                | "like" | "not_like" | "within" | "intersects" | "near" => operator,
                _ => return general(),
            };
            let operand = match operand {
                Value::Null => "Value::Null".into(),
                Value::Array(_) | Value::Object(_) => format!("json!({})", json(operand)),
                Value::Number(_) => integer(operand),
                _ => json(operand),
            };
            format!("field({}).{method}({operand})", quote(path))
        }
        _ => general(),
    }
}

fn app_name(file: &str) -> String {
    let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
    name.strip_suffix("/config").unwrap_or(name).into()
}

fn module_path(file: &str) -> Vec<String> {
    let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
    let mut path: Vec<String> = name
        .split('/')
        .filter(|part| *part != "..")
        .map(|part| {
            let name = snake(part);
            match is_keyword(&name) {
                true => format!("{name}_"),
                false => name,
            }
        })
        .collect();
    if let [.., folder, last] = path.as_slice()
        && (last == "index" || last == folder)
    {
        path.pop();
    }
    path
}

pub fn group_left(left: &[Left]) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    for entry in left {
        *counts.entry(entry.reason).or_default() += 1;
    }
    counts
}
