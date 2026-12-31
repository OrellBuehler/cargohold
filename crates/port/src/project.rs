use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

use oxc::{
    allocator::Allocator,
    ast::{
        AstKind,
        ast::{
            Argument, BindingPattern, CallExpression, Declaration, ExportDefaultDeclarationKind,
            Expression, ImportDeclarationSpecifier, MethodDefinitionKind, Program, Statement,
        },
    },
    parser::Parser,
    semantic::{AstNodes, NodeId, Semantic, SemanticBuilder, SymbolId},
    span::{GetSpan, SourceType, Span},
    syntax::operator::{LogicalOperator, UnaryOperator},
};

use crate::{
    Result,
    components::relative,
    globals, json, methods,
    translate::{AllUses, Counts, Deed, Definitions, Losses, MAX_WORK, States, deeds, is_zod},
};

const ENVIRONMENT: &str = "process.env";
const SQL: [&str; 3] = ["drizzle", ".sessions", "sql`"];

pub type FileId = usize;
pub type SiteId = usize;
type Returned<'a> = HashMap<(FileId, u32), Rc<Vec<&'a Expression<'a>>>>;
type Names = HashMap<(FileId, SymbolId), Vec<(FileId, SymbolId)>>;

pub struct Project<'a> {
    pub allocator: &'a Allocator,
    pub root: PathBuf,
    pub files: Vec<File<'a>>,
    pub sites: Vec<Site>,
    by_path: HashMap<PathBuf, FileId>,
    aliases: Aliases,
    changed: HashSet<Resolved>,
    changed_parts: HashSet<String>,
    is_in_src: bool,
    folder: PathBuf,
    pub uses_sql: bool,
    pub gaps: RefCell<HashSet<(FileId, Span)>>,
    pub unclear: RefCell<HashSet<(FileId, Span)>>,
    pub followed: RefCell<HashMap<(FileId, Span), bool>>,
    pub states: States,
    pub losses: RefCell<Losses>,
    pub counts: RefCell<Counts>,
    pub uses: RefCell<AllUses<'a>>,
    pub returned: RefCell<Returned<'a>>,
    pub tested: RefCell<HashMap<(FileId, NodeId, &'static str), bool>>,
    pub pairs: RefCell<HashSet<(FileId, NodeId)>>,
    names: OnceCell<Names>,
    pub copies_requests: OnceCell<bool>,
    pub work: Cell<usize>,
    pub definitions: Definitions,
}

pub struct File<'a> {
    pub path: PathBuf,
    pub name: String,
    pub source: &'a str,
    pub program: &'a Program<'a>,
    pub semantic: Semantic<'a>,
    pub imports: HashMap<SymbolId, Import>,
    pub exports: HashMap<String, Export>,
    pub sites: HashMap<u32, Vec<SiteId>>,
    environment: Vec<u32>,
    references: Vec<Use>,
    pub deeds: Vec<Deed>,
}

#[derive(Clone, Debug)]
pub struct Import {
    pub from: Source,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    File(FileId),
    Package(String),
}

#[derive(Clone, Debug)]
pub enum Export {
    Local(SymbolId),
    From(Source, String),
    Default,
}

#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub file: FileId,
    pub node: NodeId,
    pub span: Span,
    pub kind: SiteKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteKind {
    Array,
    Call,
    Choice,
    Decision,
    Function,
    Object,
    Schema,
}

#[derive(Clone, Copy)]
struct Use {
    start: u32,
    symbol: SymbolId,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Binding {
    pub file: FileId,
    pub name: String,
}

const SCHEMA_CHANGES: &[&str] = &[
    "array",
    "catchall",
    "extend",
    "keyof",
    "loose",
    "merge",
    "nullable",
    "nullish",
    "omit",
    "optional",
    "partial",
    "passthrough",
    "pick",
    "refine",
    "required",
    "safeExtend",
    "strict",
    "strip",
];

const SCHEMA_USES: &[&str] = &[
    "flattenError",
    "formatError",
    "parse",
    "parseAsync",
    "prettifyError",
    "safeParse",
    "safeParseAsync",
    "treeifyError",
];

const CHANGING: &[&str] = &[
    "add",
    "clear",
    "copyWithin",
    "delete",
    "fill",
    "pop",
    "push",
    "reverse",
    "set",
    "shift",
    "sort",
    "splice",
    "unshift",
];

fn is_run_later(nodes: &AstNodes<'_>, reference: NodeId) -> bool {
    nodes.ancestors(reference).any(|parent| {
        matches!(
            parent.kind(),
            AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
        )
    })
}

fn is_in_constructor(nodes: &AstNodes<'_>, node: NodeId) -> bool {
    let mut around = nodes.ancestors(node).filter(|parent| {
        matches!(
            parent.kind(),
            AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
        )
    });
    around.next().is_some_and(|function| {
        matches!(nodes.parent_kind(function.id()), AstKind::MethodDefinition(method)
            if method.kind == MethodDefinitionKind::Constructor)
    })
}

fn is_change(nodes: &AstNodes<'_>, reference: NodeId) -> bool {
    if !is_run_later(nodes, reference) {
        return false;
    }
    let mut node = reference;
    let mut method = None;
    loop {
        let own = nodes.kind(node).span();
        let parent = nodes.parent_id(node);
        match nodes.kind(parent) {
            AstKind::StaticMemberExpression(member) => method = Some(member.property.name),
            AstKind::ComputedMemberExpression(member) if member.object.span() == own => {
                method = None;
            }
            AstKind::AssignmentExpression(assignment) => {
                return node != reference && assignment.left.span() == own;
            }
            AstKind::UpdateExpression(_) => return node != reference,
            AstKind::UnaryExpression(unary) => return unary.operator == UnaryOperator::Delete,
            AstKind::CallExpression(call) if call.callee.span() == own => {
                let is_own = matches!(nodes.kind(reference), AstKind::ThisExpression(_))
                    && nodes.parent_id(reference) == node;
                return !is_own && method.is_some_and(|method| CHANGING.contains(&method.as_str()));
            }
            AstKind::CallExpression(call) => {
                let is_first = call.arguments.first().map(GetSpan::span) == Some(own);
                return is_first && call.callee.is_specific_member_access("Object", "assign");
            }
            AstKind::ChainExpression(_)
            | AstKind::ParenthesizedExpression(_)
            | AstKind::TSAsExpression(_)
            | AstKind::TSNonNullExpression(_)
            | AstKind::TSSatisfiesExpression(_) => {}
            _ => return false,
        }
        node = parent;
    }
}

impl<'a> Project<'a> {
    pub fn begin(&self) {
        if self.work.replace(0) > MAX_WORK {
            self.forget();
        }
    }

    pub fn forget(&self) {
        self.definitions.forget();
        self.followed.borrow_mut().clear();
    }

    pub fn load(allocator: &'a Allocator, root: &Path, entries: &[PathBuf]) -> Result<Self> {
        let aliases = Aliases::read(root)?;
        let source = root.join("src");
        let mut project = Self {
            allocator,
            is_in_src: entries.iter().all(|entry| entry.starts_with(&source)),
            folder: match entries.first().and_then(|entry| entry.parent()) {
                Some(folder) => folder.to_path_buf(),
                None => root.to_path_buf(),
            },
            uses_sql: false,
            gaps: RefCell::default(),
            unclear: RefCell::default(),
            followed: RefCell::default(),
            states: States::default(),
            losses: RefCell::default(),
            counts: RefCell::default(),
            uses: RefCell::default(),
            returned: RefCell::default(),
            tested: RefCell::default(),
            pairs: RefCell::default(),
            names: OnceCell::new(),
            copies_requests: OnceCell::new(),
            work: Cell::default(),
            definitions: Definitions::default(),
            root: root.to_path_buf(),
            files: Vec::new(),
            sites: Vec::new(),
            by_path: HashMap::new(),
            aliases: Aliases::default(),
            changed: HashSet::new(),
            changed_parts: HashSet::new(),
        };
        let mut queue: VecDeque<PathBuf> = VecDeque::new();
        let mut seen = HashSet::new();
        for entry in entries {
            if seen.insert(entry.clone()) {
                queue.push_back(entry.clone());
            }
        }
        while let Some(path) = queue.pop_front() {
            let file = File::parse(allocator, root, &path)?;
            project.uses_sql |= SQL.iter().any(|mark| file.source.contains(mark));
            for specifier in file.specifiers().into_iter().chain(file.handlers()) {
                if let Some(found) = aliases.resolve(&path, specifier)
                    && seen.insert(found.clone())
                {
                    queue.push_back(found);
                }
            }
            project.by_path.insert(path, project.files.len());
            project.files.push(file);
        }
        for id in 0..project.files.len() {
            let path = project.files[id].path.clone();
            let by_path = &project.by_path;
            let locate = |specifier: &str| match aliases.resolve(&path, specifier) {
                Some(found) => Source::File(by_path[&found]),
                None => Source::Package(specifier.into()),
            };
            let (imports, exports) = project.files[id].links(&locate);
            project.files[id].imports = imports;
            project.files[id].exports = exports;
        }
        for id in 0..project.files.len() {
            project.add_sites(id);
        }
        for id in 0..project.files.len() {
            project.add_choices(id);
            project.add_schemas(id);
        }
        project.aliases = aliases;
        project.changed = project.find_changed();
        project.changed_parts = project.find_changed_parts();
        Ok(project)
    }

    pub fn name_of(&self, file: FileId) -> &str {
        self.within(&self.files[file].name)
    }

    pub fn within<'n>(&self, name: &'n str) -> &'n str {
        match name.strip_prefix("src/") {
            Some(inner) if self.is_in_src => inner,
            _ => name,
        }
    }

    pub fn place_in_port(&self, path: &Path) -> Option<String> {
        self.place_from(&self.folder, path)
    }

    pub fn place_from(&self, folder: &Path, path: &Path) -> Option<String> {
        let source = self.root.join("src");
        path.starts_with(&self.root).then(|| match self.is_in_src {
            true if path.starts_with(&source) => relative(&source, path),
            true => relative(&self.root, path),
            false => relative(folder, path),
        })
    }

    pub fn original_of(&self, folder: &Path, path: &str) -> PathBuf {
        if !self.is_in_src {
            return folder.join(path);
        }
        let [own, outer] = [self.root.join("src"), self.root.clone()].map(|own| own.join(path));
        match !own.exists() && outer.exists() {
            true => outer,
            false => own,
        }
    }

    pub fn is_changed(&self, place: &Resolved) -> bool {
        self.changed.contains(place)
    }

    pub fn is_changed_part(&self, name: &str) -> bool {
        self.changed_parts.contains(name)
    }

    pub fn module_part(&self, file: FileId, symbol: SymbolId, name: &str) -> Option<Resolved> {
        match self.files[file].imports.get(&symbol) {
            Some(import) if import.name == "*" && matches!(import.from, Source::File(_)) => {
                Some(self.resolve_export(&import.from, name, 0))
            }
            _ => None,
        }
    }

    pub fn is_set_later(&self, file: FileId, symbol: SymbolId) -> bool {
        let semantic = &self.files[file].semantic;
        semantic.symbol_references(symbol).any(|reference| {
            reference.is_write() && is_run_later(semantic.nodes(), reference.node_id())
        })
    }

    fn find_changed(&self) -> HashSet<Resolved> {
        let mut changed = HashSet::new();
        for (id, file) in self.files.iter().enumerate() {
            let nodes = file.semantic.nodes();
            for symbol in file.semantic.scoping().symbol_ids() {
                let mut references = file.semantic.symbol_references(symbol);
                if references.any(|reference| is_change(nodes, reference.node_id())) {
                    changed.insert(self.resolve(id, symbol));
                }
            }
        }
        changed
    }

    fn find_changed_parts(&self) -> HashSet<String> {
        let mut changed = HashSet::new();
        for file in &self.files {
            let nodes = file.semantic.nodes();
            for node in nodes.iter() {
                if let AstKind::ThisExpression(_) = node.kind()
                    && let AstKind::StaticMemberExpression(member) = nodes.parent_kind(node.id())
                    && !is_in_constructor(nodes, node.id())
                    && is_change(nodes, node.id())
                {
                    changed.insert(member.property.name.to_string());
                }
            }
        }
        changed
    }

    pub fn function(&self, file: FileId, name: &str) -> Option<SiteId> {
        (0..self.sites.len()).find(|site| {
            let own = &self.sites[*site];
            own.file == file
                && own.kind == SiteKind::Function
                && self
                    .binding(*site)
                    .is_some_and(|binding| binding.name == name)
        })
    }

    fn add_sites(&mut self, id: FileId) {
        let file = &mut self.files[id];
        for node in file.semantic.nodes().iter() {
            let kind = match node.kind() {
                AstKind::ArrayExpression(_) => SiteKind::Array,
                AstKind::ObjectExpression(_) => SiteKind::Object,
                AstKind::ArrowFunctionExpression(_) => SiteKind::Function,
                AstKind::Function(function) if function.body.is_some() => SiteKind::Function,
                AstKind::CallExpression(_) => SiteKind::Call,
                _ => continue,
            };
            let span = node.kind().span();
            let site = self.sites.len();
            self.sites.push(Site {
                file: id,
                node: node.id(),
                span,
                kind,
            });
            file.sites.entry(span.start).or_default().push(site);
        }
    }

    fn add_choices(&mut self, id: FileId) {
        let file = &self.files[id];
        if file.is_client() {
            return;
        }
        let nodes = file.semantic.nodes();
        let mut choices = Vec::new();
        for node in nodes.iter() {
            let kind = node.kind();
            if let AstKind::CallExpression(call) = kind
                && self.gives_environment(id, call)
            {
                choices.push(Site {
                    file: id,
                    node: node.id(),
                    span: call.span,
                    kind: SiteKind::Decision,
                });
            }
            let (test, is_value) = match kind {
                AstKind::ConditionalExpression(choice) => (&choice.test, true),
                AstKind::LogicalExpression(choice) if choice.operator == LogicalOperator::And => {
                    (&choice.left, true)
                }
                AstKind::IfStatement(choice) => (&choice.test, false),
                AstKind::SwitchStatement(choice) => (&choice.discriminant, false),
                _ => continue,
            };
            if !self.reads_environment(id, test.span()) {
                continue;
            }
            let span = kind.span();
            let is_choice = is_value
                && !is_in_function(nodes, node.id())
                && !span.source_text(file.source).contains("await ");
            let (span, kind) = match is_choice {
                true => (span, SiteKind::Choice),
                false => (test.span(), SiteKind::Decision),
            };
            choices.push(Site {
                file: id,
                node: node.id(),
                span,
                kind,
            });
        }
        for choice in choices {
            let sites = self.files[id].sites.entry(choice.span.start);
            sites.or_default().push(self.sites.len());
            self.sites.push(choice);
        }
    }

    fn add_schemas(&mut self, id: FileId) {
        let file = &self.files[id];
        if file.is_client() {
            return;
        }
        let nodes = file.semantic.nodes();
        let mut schemas: Vec<(NodeId, Span)> = Vec::new();
        for node in nodes.iter() {
            if let AstKind::CallExpression(call) = node.kind()
                && !schemas
                    .iter()
                    .any(|(_, span)| span.contains_inclusive(call.span))
                && (is_in_function(nodes, node.id()) || is_used_at_once(nodes, node.id()))
                && self.makes_schema(id, call)
                && self.can_run_first(id, call.span)
            {
                schemas.push((node.id(), call.span));
            }
        }
        for (node, span) in schemas {
            let sites = self.files[id].sites.entry(span.start);
            sites.or_default().push(self.sites.len());
            self.sites.push(Site {
                file: id,
                node,
                span,
                kind: SiteKind::Schema,
            });
        }
    }

    fn makes_schema(&self, id: FileId, call: &CallExpression<'_>) -> bool {
        let mut callee = &call.callee;
        let mut method = None;
        let root = loop {
            match callee.get_inner_expression() {
                Expression::CallExpression(call) => callee = &call.callee,
                Expression::StaticMemberExpression(member) => {
                    method.get_or_insert(member.property.name.as_str());
                    callee = &member.object;
                }
                Expression::Identifier(root) => break root,
                _ => return false,
            }
        };
        let file = &self.files[id];
        let scoping = file.semantic.scoping();
        let Some(symbol) = scoping.get_reference(root.reference_id()).symbol_id() else {
            return false;
        };
        let root = self.resolve(id, symbol);
        let is_zod = matches!(&root, Resolved::Package(package, name) if is_zod(package, name));
        match method {
            Some(method) if is_zod => !SCHEMA_USES.contains(&method),
            Some(method) => {
                matches!(root, Resolved::Local(..))
                    && SCHEMA_CHANGES.contains(&method)
                    && scoping.symbol_scope_id(symbol) == scoping.root_scope_id()
            }
            None => is_zod,
        }
    }

    fn can_run_first(&self, id: FileId, span: Span) -> bool {
        let file = &self.files[id];
        let scoping = file.semantic.scoping();
        let is_at_top =
            |symbol: &SymbolId| scoping.symbol_scope_id(*symbol) == scoping.root_scope_id();
        let mut nodes = file.semantic.nodes().iter();
        self.free_variables_in(id, span, None).iter().all(is_at_top)
            && !nodes.any(|node| {
                let kind = node.kind();
                span.contains_inclusive(kind.span())
                    && matches!(
                        kind,
                        AstKind::AwaitExpression(_)
                            | AstKind::Super(_)
                            | AstKind::ThisExpression(_)
                            | AstKind::YieldExpression(_)
                    )
            })
    }

    pub fn schema_site(&self, file: FileId, span: Span) -> Option<SiteId> {
        let sites = self.files[file].sites.get(&span.start)?.iter().copied();
        let mut sites = sites.filter(|site| self.sites[*site].kind == SiteKind::Schema);
        sites.find(|site| self.sites[*site].span == span)
    }

    fn gives_environment(&self, id: FileId, call: &CallExpression<'_>) -> bool {
        let Expression::Identifier(callee) = &call.callee else {
            return false;
        };
        let scoping = self.files[id].semantic.scoping();
        let reference = scoping.get_reference(callee.reference_id());
        let is_own = reference
            .symbol_id()
            .is_some_and(|symbol| matches!(self.resolve(id, symbol), Resolved::Local(..)));
        let mut arguments = call.arguments.iter();
        is_own
            && arguments.any(|argument| {
                let is_plain = !matches!(
                    argument,
                    Argument::ArrayExpression(_)
                        | Argument::ObjectExpression(_)
                        | Argument::ArrowFunctionExpression(_)
                        | Argument::FunctionExpression(_)
                );
                is_plain && self.reads_environment(id, argument.span())
            })
    }

    pub fn is_run_later(&self, site: SiteId) -> bool {
        let Site { file, node, .. } = self.sites[site];
        is_in_function(self.files[file].semantic.nodes(), node)
    }

    pub fn reads_environment(&self, file: FileId, span: Span) -> bool {
        self.reaches(file, span, &mut HashSet::new(), &mut |id, span| {
            let positions = &self.files[id].environment;
            let first = positions.partition_point(|at| *at < span.start);
            positions.get(first).is_some_and(|at| *at < span.end)
        })
    }

    pub fn is_written(&self, file: FileId, span: Span) -> bool {
        !self.reads_environment(file, span)
            && !self.reaches(file, span, &mut HashSet::new(), &mut |id, span| {
                let references = &self.files[id].references;
                let from = references.partition_point(|own| own.start < span.start);
                let mut own = references[from..]
                    .iter()
                    .take_while(|own| own.start < span.end);
                own.any(|own| !matches!(self.resolve(id, own.symbol), Resolved::Local(..)))
            })
    }

    pub fn is_constant(&self, file: FileId, span: Span) -> bool {
        let scoping = self.files[file].semantic.scoping();
        let mut used = self.free_variables_in(file, span, None).into_iter();
        used.all(|symbol| scoping.symbol_scope_id(symbol) == scoping.root_scope_id())
            && self.is_written(file, span)
    }

    pub fn texts(&self) -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        for file in &self.files {
            for node in file.semantic.nodes().iter() {
                let text = match node.kind() {
                    AstKind::JSXText(text) => Some(text.value.as_str()),
                    AstKind::StringLiteral(text) => text.value.as_str(),
                    AstKind::TemplateElement(text) => {
                        text.value.cooked.as_ref().and_then(|text| text.as_str())
                    }
                    _ => None,
                };
                found.extend(text.map(str::to_string));
            }
            for specifier in file.specifiers() {
                if specifier.ends_with(".json") {
                    let places = self.aliases.places(&file.path, specifier);
                    let text = places.iter().find_map(|path| fs::read(path).ok());
                    let data = text.and_then(|text| serde_json::from_slice(&text).ok());
                    json::add_texts(&data.unwrap_or_default(), &mut found);
                }
            }
        }
        found
    }

    pub fn decisions(&self, file: FileId, span: Span) -> Vec<SiteId> {
        let mut found = Vec::new();
        self.reaches(file, span, &mut HashSet::new(), &mut |id, span| {
            let sites = self.files[id].sites.iter();
            let own = sites
                .filter(|(at, _)| (span.start..span.end).contains(at))
                .flat_map(|(_, sites)| sites)
                .filter(|site| {
                    matches!(
                        self.sites[**site].kind,
                        SiteKind::Choice | SiteKind::Decision
                    )
                });
            found.extend(own);
            false
        });
        found
    }

    pub fn comes_back(&self, file: FileId, span: Span) -> bool {
        let mut is_start = true;
        self.reaches(file, span, &mut HashSet::new(), &mut |id, own| {
            !std::mem::take(&mut is_start)
                && id == file
                && own.start <= span.start
                && span.end <= own.end
        })
    }

    fn reaches(
        &self,
        id: FileId,
        span: Span,
        seen: &mut HashSet<(FileId, SymbolId)>,
        is_found: &mut impl FnMut(FileId, Span) -> bool,
    ) -> bool {
        if is_found(id, span) {
            return true;
        }
        let file = &self.files[id];
        let from = file
            .references
            .partition_point(|reference| reference.start < span.start);
        file.references[from..]
            .iter()
            .take_while(|reference| reference.start < span.end)
            .any(|reference| {
                let Resolved::Local(id, symbol) = self.resolve(id, reference.symbol) else {
                    return false;
                };
                let semantic = &self.files[id].semantic;
                let declared = semantic.scoping().symbol_declaration(symbol);
                let span = semantic.nodes().kind(declared).span();
                seen.insert((id, symbol)) && self.reaches(id, span, seen, is_found)
            })
    }

    pub fn variables(&self) -> BTreeMap<String, String> {
        let mut variables = BTreeMap::new();
        for (id, file) in self.files.iter().enumerate() {
            for (name, at) in file.variables() {
                let location = || self.line(id, at);
                variables.entry(name).or_insert_with(location);
            }
        }
        variables
    }

    pub fn file(&self, path: &Path) -> Option<FileId> {
        self.by_path.get(path).copied()
    }

    pub fn resolve_from(&self, folder: &Path, specifier: &str) -> Option<PathBuf> {
        self.aliases.resolve(&folder.join("index.ts"), specifier)
    }

    pub fn functions_around(&self, site: SiteId) -> impl Iterator<Item = SiteId> {
        let Site { file, node, .. } = self.sites[site];
        let nodes = self.files[file].semantic.nodes();
        nodes
            .ancestor_kinds(node)
            .filter(|kind| {
                matches!(
                    kind,
                    AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
                )
            })
            .filter_map(move |kind| self.site_of(file, kind.span()))
    }

    pub fn kind(&self, site: SiteId) -> AstKind<'a> {
        let site = self.sites[site];
        self.files[site.file].semantic.nodes().kind(site.node)
    }

    pub fn text(&self, site: SiteId) -> &'a str {
        let site = self.sites[site];
        site.span.source_text(self.files[site.file].source)
    }

    pub fn location(&self, site: SiteId) -> String {
        let Site { file, span, .. } = self.sites[site];
        self.line(file, span.start)
    }

    pub fn line(&self, file: FileId, at: u32) -> String {
        let file = &self.files[file];
        let line = file.source[..at as usize].matches('\n').count() + 1;
        format!("{}:{line}", file.name)
    }

    pub fn site_of(&self, file: FileId, span: Span) -> Option<SiteId> {
        let sites = self.files[file].sites.get(&span.start)?;
        sites
            .iter()
            .copied()
            .find(|site| self.sites[*site].span == span)
    }

    pub fn binding(&self, site: SiteId) -> Option<Binding> {
        let Site { file, node, .. } = self.sites[site];
        let nodes = self.files[file].semantic.nodes();
        let name = binding_name(nodes, node)?;
        Some(Binding { file, name })
    }

    pub fn known_names(&self, id: FileId) -> Vec<&str> {
        let file = &self.files[id];
        let scoping = file.semantic.scoping();
        let mut symbols: Vec<SymbolId> = file.used_symbols().collect();
        symbols.sort_unstable();
        symbols.dedup();
        symbols
            .into_iter()
            .filter(|symbol| {
                let is_package = matches!(
                    file.imports.get(symbol),
                    Some(import) if matches!(import.from, Source::Package(_)) || import.name == "*"
                );
                !is_package && scoping.symbol_scope_id(*symbol) == scoping.root_scope_id()
            })
            .map(|symbol| scoping.symbol_name(symbol))
            .collect()
    }

    pub fn resolve(&self, file: FileId, symbol: SymbolId) -> Resolved {
        let own = &self.files[file];
        match own.imports.get(&symbol) {
            Some(import) => self.resolve_export(&import.from, &import.name, 0),
            None => Resolved::Local(file, symbol),
        }
    }

    pub fn names_of(&self, own: (FileId, SymbolId)) -> Vec<(FileId, SymbolId)> {
        let names = self.names.get_or_init(|| {
            let mut names: HashMap<_, Vec<_>> = HashMap::new();
            for (id, file) in self.files.iter().enumerate() {
                for symbol in file.imports.keys() {
                    if let Resolved::Local(from, own) = self.resolve(id, *symbol) {
                        names.entry((from, own)).or_default().push((id, *symbol));
                    }
                }
            }
            names
        });
        let others = names.get(&own).into_iter().flatten().copied();
        [own].into_iter().chain(others).collect()
    }

    fn resolve_export(&self, from: &Source, name: &str, depth: usize) -> Resolved {
        let file = match from {
            Source::File(file) => *file,
            Source::Package(package) => {
                return Resolved::Package(package.clone(), name.into());
            }
        };
        let exports = &self.files[file].exports;
        match exports.get(name) {
            Some(Export::Local(symbol)) => self.resolve(file, *symbol),
            Some(Export::From(source, name)) if depth < 20 => {
                self.resolve_export(source, name, depth + 1)
            }
            Some(Export::Default) => Resolved::Default(file),
            _ => exports
                .iter()
                .filter(|(key, _)| key.starts_with('*') && depth < 20)
                .find_map(|(_, export)| match export {
                    Export::From(source, _) => match self.resolve_export(source, name, depth + 1) {
                        Resolved::Unknown | Resolved::Package(..) => None,
                        found => Some(found),
                    },
                    _ => None,
                })
                .unwrap_or(Resolved::Unknown),
        }
    }

    pub fn free_variables(&self, site: SiteId) -> Vec<SymbolId> {
        let Site { file, span, .. } = self.sites[site];
        let own_name = match self.kind(site) {
            AstKind::Function(function) if function.is_declaration() => {
                function.id.as_ref().map(|name| name.span)
            }
            _ => None,
        };
        self.free_variables_in(file, span, own_name)
    }

    fn free_variables_in(&self, file: FileId, span: Span, own_name: Option<Span>) -> Vec<SymbolId> {
        let file = &self.files[file];
        let scoping = file.semantic.scoping();
        let from = file
            .references
            .partition_point(|reference| reference.start < span.start);
        let mut symbols: Vec<SymbolId> = Vec::new();
        for reference in &file.references[from..] {
            if reference.start >= span.end {
                break;
            }
            let declared = scoping.symbol_span(reference.symbol);
            let is_inside = declared.start >= span.start
                && declared.end <= span.end
                && own_name != Some(declared);
            if !is_inside && !symbols.contains(&reference.symbol) {
                symbols.push(reference.symbol);
            }
        }
        symbols
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Resolved {
    Local(FileId, SymbolId),
    Default(FileId),
    Package(String, String),
    Unknown,
}

fn binding_name(nodes: &AstNodes<'_>, node: NodeId) -> Option<String> {
    if let AstKind::Function(function) = nodes.kind(node)
        && function.is_declaration()
    {
        let is_default = matches!(
            nodes.parent_kind(node),
            AstKind::ExportDefaultDeclaration(_)
        );
        return is_top_level(nodes, node).then(|| match &function.id {
            Some(id) if !is_default => id.name.to_string(),
            _ => "default".into(),
        });
    }
    let mut current = node;
    loop {
        current = nodes.parent_id(current);
        match nodes.kind(current) {
            AstKind::TSAsExpression(_)
            | AstKind::TSSatisfiesExpression(_)
            | AstKind::TSNonNullExpression(_)
            | AstKind::AwaitExpression(_)
            | AstKind::ParenthesizedExpression(_) => {}
            AstKind::ExportDefaultDeclaration(_) => return Some("default".into()),
            AstKind::VariableDeclarator(declarator) => {
                let name = declarator.id.get_binding_identifier()?.name.to_string();
                let declaration = nodes.parent_id(current);
                return is_top_level(nodes, declaration).then_some(name);
            }
            _ => return None,
        }
    }
}

fn is_used_at_once(nodes: &AstNodes<'_>, node: NodeId) -> bool {
    matches!(nodes.parent_kind(node), AstKind::StaticMemberExpression(member)
        if matches!(&*member.property.name, "parse" | "safeParse"))
}

fn is_in_function(nodes: &AstNodes<'_>, node: NodeId) -> bool {
    nodes.ancestors(node).any(|parent| {
        matches!(
            parent.kind(),
            AstKind::ArrowFunctionExpression(_) | AstKind::Function(_) | AstKind::Class(_)
        )
    })
}

fn is_top_level(nodes: &AstNodes<'_>, node: NodeId) -> bool {
    let parent = nodes.parent_id(node);
    match nodes.kind(parent) {
        AstKind::Program(_) | AstKind::ExportDefaultDeclaration(_) => true,
        AstKind::ExportDeclaration(_) => {
            matches!(nodes.parent_kind(parent), AstKind::Program(_))
        }
        _ => false,
    }
}

impl<'a> File<'a> {
    fn parse(allocator: &'a Allocator, root: &Path, path: &Path) -> Result<Self> {
        let source =
            fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let source = allocator.alloc_str(&source);
        let kind = SourceType::from_path(path).map_err(|error| error.to_string())?;
        let parsed = Parser::new(allocator, source, kind).parse();
        if let Some(error) = parsed.diagnostics.first() {
            return Err(format!("{}: {error}", path.display()).into());
        }
        let mut program = parsed.program;
        globals::shorten(allocator, &mut program);
        methods::as_functions(allocator, &mut program);
        let program: &'a Program<'a> = allocator.alloc(program);
        let semantic = SemanticBuilder::new()
            .with_build_nodes(true)
            .build(program)
            .semantic;
        let scoping = semantic.scoping();
        let mut references = Vec::new();
        for symbol in scoping.symbol_ids() {
            for reference in scoping.get_resolved_references(symbol) {
                if !reference.is_type() || reference.is_value() {
                    references.push(Use {
                        start: semantic.reference_span(reference).start,
                        symbol,
                    });
                }
            }
        }
        references.sort_by_key(|reference| reference.start);
        let mut environment: Vec<u32> = semantic
            .nodes()
            .iter()
            .filter(|node| {
                node.kind()
                    .as_member_expression_kind()
                    .is_some_and(|member| {
                        member.object().is_specific_id("process")
                            && member
                                .static_property_name()
                                .is_some_and(|name| name == "env")
                    })
            })
            .map(|node| node.kind().span().start)
            .collect();
        environment.sort_unstable();
        let deeds = deeds(&semantic);
        Ok(Self {
            path: path.to_path_buf(),
            name: relative(root, path),
            source,
            program,
            semantic,
            imports: HashMap::new(),
            exports: HashMap::new(),
            sites: HashMap::new(),
            environment,
            references,
            deeds,
        })
    }

    pub fn is_client(&self) -> bool {
        self.program
            .directives
            .iter()
            .any(|directive| directive.directive == "use client")
    }

    pub fn used_symbols(&self) -> impl Iterator<Item = SymbolId> {
        self.references.iter().map(|reference| reference.symbol)
    }

    fn specifiers(&self) -> Vec<&'a str> {
        self.program
            .body
            .iter()
            .filter_map(|statement| match statement {
                Statement::ImportDeclaration(import) if !import.import_kind.is_type() => {
                    Some(import.source.value.as_str().unwrap_or_default())
                }
                Statement::ExportFromDeclaration(export) if !export.export_kind.is_type() => {
                    Some(export.source.value.as_str().unwrap_or_default())
                }
                Statement::ExportAllDeclaration(export) if !export.export_kind.is_type() => {
                    Some(export.source.value.as_str().unwrap_or_default())
                }
                _ => None,
            })
            .collect()
    }

    fn handlers(&self) -> Vec<&'a str> {
        if !self.source.contains("'#") && !self.source.contains("\"#") {
            return Vec::new();
        }
        self.semantic
            .nodes()
            .iter()
            .filter_map(|node| match node.kind() {
                AstKind::StringLiteral(text) => text.value.as_str(),
                _ => None,
            })
            .filter(|text| text.starts_with('.') && text.ends_with(".ts"))
            .collect()
    }

    fn links(
        &self,
        locate: &dyn Fn(&str) -> Source,
    ) -> (HashMap<SymbolId, Import>, HashMap<String, Export>) {
        let mut imports = HashMap::new();
        let mut exports = HashMap::new();
        let scoping = self.semantic.scoping();
        let root = scoping.root_scope_id();
        let local = |name: &str| scoping.get_binding(root, name.into());
        for statement in &self.program.body {
            match statement {
                Statement::ImportDeclaration(import) if !import.import_kind.is_type() => {
                    let from = locate(import.source.value.as_str().unwrap_or_default());
                    for specifier in import.specifiers.iter().flatten() {
                        let (binding, name) = match specifier {
                            ImportDeclarationSpecifier::ImportSpecifier(specifier) => {
                                if specifier.import_kind.is_type() {
                                    continue;
                                }
                                (&specifier.local, specifier.imported.name().to_string())
                            }
                            ImportDeclarationSpecifier::ImportDefaultSpecifier(specifier) => {
                                (&specifier.local, "default".into())
                            }
                            ImportDeclarationSpecifier::ImportNamespaceSpecifier(specifier) => {
                                (&specifier.local, "*".into())
                            }
                        };
                        imports.insert(
                            binding.symbol_id(),
                            Import {
                                from: from.clone(),
                                name,
                            },
                        );
                    }
                }
                Statement::ExportFromDeclaration(export) if !export.export_kind.is_type() => {
                    let from = locate(export.source.value.as_str().unwrap_or_default());
                    for specifier in &export.specifiers {
                        exports.insert(
                            specifier.exported.name().to_string(),
                            Export::From(from.clone(), specifier.local.name().to_string()),
                        );
                    }
                }
                Statement::ExportAllDeclaration(export) if !export.export_kind.is_type() => {
                    let from = locate(export.source.value.as_str().unwrap_or_default());
                    let name = match &export.exported {
                        Some(name) => name.name().to_string(),
                        None => format!("*{}", exports.len()),
                    };
                    exports.insert(name, Export::From(from, "*".into()));
                }
                Statement::ExportNamedDeclaration(export) if !export.export_kind.is_type() => {
                    for specifier in &export.specifiers {
                        if let Some(symbol) = local(&specifier.local.name()) {
                            exports.insert(
                                specifier.exported.name().to_string(),
                                Export::Local(symbol),
                            );
                        }
                    }
                }
                Statement::ExportDeclaration(export) => match &export.declaration {
                    Declaration::VariableDeclaration(declaration) => {
                        for declarator in &declaration.declarations {
                            for binding in declarator.id.get_binding_identifiers() {
                                exports.insert(
                                    binding.name.to_string(),
                                    Export::Local(binding.symbol_id()),
                                );
                            }
                        }
                    }
                    Declaration::FunctionDeclaration(function) => {
                        if let Some(id) = &function.id {
                            exports.insert(id.name.to_string(), Export::Local(id.symbol_id()));
                        }
                    }
                    Declaration::ClassDeclaration(class) => {
                        if let Some(id) = &class.id {
                            exports.insert(id.name.to_string(), Export::Local(id.symbol_id()));
                        }
                    }
                    Declaration::TSEnumDeclaration(own) => {
                        let id = &own.id;
                        exports.insert(id.name.to_string(), Export::Local(id.symbol_id()));
                    }
                    _ => {}
                },
                Statement::ExportDefaultDeclaration(export) => {
                    let symbol = match &export.declaration {
                        ExportDefaultDeclarationKind::Identifier(name) => local(&name.name),
                        _ => None,
                    };
                    exports.insert(
                        "default".into(),
                        symbol.map_or(Export::Default, Export::Local),
                    );
                }
                _ => {}
            }
        }
        (imports, exports)
    }

    fn variables(&self) -> Vec<(String, u32)> {
        let is_environment = |own: &Expression<'_>| self.is_environment(own);
        let mut found = Vec::new();
        for node in self.semantic.nodes().iter() {
            let at = node.kind().span().start;
            if let Some(member) = node.kind().as_member_expression_kind()
                && is_environment(member.object())
                && let Some(name) = member.static_property_name()
                && let Some(name) = name.as_str()
            {
                found.push((name.into(), at));
            }
            if let AstKind::VariableDeclarator(declarator) = node.kind()
                && declarator.init.as_ref().is_some_and(is_environment)
                && let BindingPattern::ObjectPattern(pattern) = &declarator.id
            {
                let names = pattern.properties.iter();
                found.extend(names.filter_map(|own| Some((json::key(&own.key)?, at))));
            }
        }
        found
    }

    pub fn variable_of(&self, symbol: SymbolId) -> Option<(String, Option<&'a Expression<'a>>)> {
        let nodes = self.semantic.nodes();
        let declaration = self.semantic.scoping().symbol_declaration(symbol);
        let AstKind::VariableDeclarator(declarator) = nodes.kind(declaration) else {
            return None;
        };
        let BindingPattern::ObjectPattern(pattern) = &declarator.id else {
            return None;
        };
        if !self.is_environment(declarator.init.as_ref()?) {
            return None;
        }
        pattern.properties.iter().find_map(|property| {
            let (name, default) = match &property.value {
                BindingPattern::AssignmentPattern(own) => (&own.left, Some(&own.right)),
                own => (own, None),
            };
            let name = name.get_binding_identifier()?;
            let is_own = name.symbol_id() == symbol;
            is_own.then_some((json::key(&property.key)?, default))
        })
    }

    pub fn is_environment(&self, expression: &Expression<'_>) -> bool {
        expression.span().source_text(self.source) == ENVIRONMENT
    }

    pub fn initializer(&self, symbol: SymbolId) -> Option<&'a Expression<'a>> {
        let nodes = self.semantic.nodes();
        let declaration = self.semantic.scoping().symbol_declaration(symbol);
        match nodes.kind(declaration) {
            AstKind::VariableDeclarator(declarator)
                if declarator.id.get_binding_identifier().is_some()
                    && is_top_level(nodes, nodes.parent_id(declaration)) =>
            {
                declarator.init.as_ref()
            }
            _ => None,
        }
    }
}

#[derive(Default)]
struct Aliases {
    base: PathBuf,
    paths: Vec<(String, String)>,
}

impl Aliases {
    fn read(root: &Path) -> Result<Self> {
        let mut aliases = Self {
            base: root.to_path_buf(),
            paths: Vec::new(),
        };
        let Ok(text) = fs::read_to_string(root.join("tsconfig.json")) else {
            return Ok(aliases);
        };
        let allocator = Allocator::default();
        let text = format!("({text}\n)");
        let parsed = Parser::new(&allocator, &text, SourceType::ts()).parse();
        let Some(Statement::ExpressionStatement(statement)) = parsed.program.body.first() else {
            return Err("tsconfig.json is not an object".into());
        };
        let config = crate::json::literal(&statement.expression).unwrap_or_default();
        let options = &config["compilerOptions"];
        if let Some(base) = options["baseUrl"].as_str() {
            aliases.base = root.join(base);
        }
        for (from, to) in options["paths"].as_object().into_iter().flatten() {
            if let Some(to) = to.get(0).and_then(|to| to.as_str()) {
                aliases.paths.push((from.clone(), to.into()));
            }
        }
        Ok(aliases)
    }

    fn resolve(&self, from: &Path, specifier: &str) -> Option<PathBuf> {
        if specifier == "payload" || specifier.starts_with("@payloadcms/") {
            return None;
        }
        self.places(from, specifier)
            .iter()
            .find_map(|path| find_file(path))
    }

    fn places(&self, from: &Path, specifier: &str) -> Vec<PathBuf> {
        if specifier.starts_with('.') {
            let folder = from.parent().unwrap_or(from);
            return vec![folder.join(specifier)];
        }
        let places = self.paths.iter().filter_map(|(alias, target)| {
            let path = match alias.split_once('*') {
                Some((before, after)) => {
                    target.replacen('*', specifier.strip_prefix(before)?.strip_suffix(after)?, 1)
                }
                None if alias == specifier => target.clone(),
                None => return None,
            };
            Some(self.base.join(path))
        });
        places.collect()
    }
}

pub fn find_config(root: &Path) -> Result<PathBuf> {
    let known = Aliases::read(root)?.resolve(root, "@payload-config");
    let usual = ["src/payload.config", "payload.config"];
    known
        .or_else(|| usual.iter().find_map(|name| find_file(&root.join(name))))
        .ok_or_else(|| {
            let folder = root.display();
            format!("There is no payload.config.ts in {folder} or its folder src").into()
        })
}

pub fn find_file(path: &Path) -> Option<PathBuf> {
    const EXTENSIONS: [&str; 5] = ["ts", "tsx", "js", "jsx", "mjs"];
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut candidates = Vec::new();
    match extension.as_str() {
        "js" | "jsx" | "mjs" => {
            candidates.extend(["ts", "tsx"].map(|extension| path.with_extension(extension)));
            candidates.push(path.to_path_buf());
        }
        "ts" | "tsx" => candidates.push(path.to_path_buf()),
        _ => {}
    }
    let text = path.to_string_lossy().into_owned();
    candidates.extend(EXTENSIONS.map(|extension| PathBuf::from(format!("{text}.{extension}"))));
    candidates.extend(EXTENSIONS.map(|extension| path.join(format!("index.{extension}"))));
    candidates
        .into_iter()
        .find(|candidate| candidate.is_file() && !candidate.to_string_lossy().ends_with(".d.ts"))
        .and_then(|found| found.canonicalize().ok())
}
