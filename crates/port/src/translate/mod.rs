mod answers;
mod big_ints;
mod blocks;
mod callbacks;
mod calls;
mod changes;
mod classes;
mod closures;
mod collections;
mod conditions;
mod copies;
mod counts;
mod database;
mod dates;
mod definitions;
mod errors;
mod files;
mod flows;
mod functions;
mod gaps;
mod hashes;
mod identity;
mod intl;
mod latest;
mod limits;
mod local_api;
mod locks;
mod logins;
mod loops;
mod lost;
mod made;
mod marks;
mod maybe;
mod mcp;
mod members;
mod operations;
mod options;
mod outputs;
mod packages;
mod parts;
mod reads;
mod responses;
mod rich_texts;
mod schedules;
mod schemas;
mod shares;
mod sql;
mod statements;
mod states;
mod stores;
mod survey;
mod tables;
mod tasks;
#[cfg(test)]
mod tests;
mod texts;
mod timers;
mod transactions;
mod values;
mod variables;
mod waits;
mod web;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fmt,
    rc::Rc,
};

use oxc::{
    ast::{
        AstKind,
        ast::{
            ArrowFunctionBody, AssignmentPattern, BindingIdentifier, BindingPattern,
            CallExpression, ChainElement, ComputedMemberExpression, Expression, FormalParameters,
            IdentifierReference, Statement, StaticMemberExpression,
        },
    },
    semantic::SymbolId,
    span::{GetSpan, Span},
};
use serde_json::{Map, Value};

use crate::{
    closure::NODE_ENV,
    graph::{Graph, Item, Node, NodeIndex, NodeKind},
    json,
    module::JS_FUNCTIONS,
    project::{FileId, Project, Resolved, SiteId},
    rust::{is_keyword, quote, snake},
    shapes::Signature,
};
pub use calls::VALIDATORS;
use changes::Target;
pub use copies::{AllUses, Losses};
pub use counts::Counts;
use dates::is_fixed_date;
pub use definitions::Definitions;
use definitions::Functions;
use functions::Given;
pub use functions::{HELPER, Helper};
pub use lost::{Deed, deeds};
use made::Made;
use members::{
    ADDRESS, CMS, COLLECTION_CONFIG, COLLECTION_IN, COLLECTION_PARTS, CONFIG, DATABASE, FETCHED,
    GLOBAL_PARTS, Kind, LINK, Member, Nothing, PARSED, Parameters, REQUEST, TOOL_RESPONSE, UPLOAD,
    parameters,
};
use operations::FILE_PART;
pub use outputs::Output;
pub use packages::is_known_package;
use responses::{Answers, answered_value};
pub use schemas::{checked_environment, environment_guards, is_zod};
pub use states::State;
pub use states::States;
use stores::Moved;
pub use survey::{Reason, blockers};
pub use texts::pattern_code;
pub use variables::variables;

const MAX_CLOSURE_LENGTH: usize = 200;
const MAX_LIST_LENGTH: usize = 60;
const THROWS: &str = "throws an error";
const CONSTANT: &str = "constant_of_the_app_";
const INFINITY: &str = "f64::INFINITY";
const OUTER_JOB: &str = "args.job";
const WAIT: &str = ".await";
const MAYBE_PARAMS: &str = ".params()";
const ERROR_PARTS: [&str; 7] = [
    "cause",
    "code",
    "column",
    "constraint",
    "detail",
    "schema",
    "table",
];
pub const MAX_WORK: usize = if cfg!(test) { 50_000 } else { 1_000_000 };
const TOO_MUCH_WORK: &str = "takes too many steps to convert, so reasons can be missing";
const LOOP: &str = "calls a function that calls it";
const LATER_WAIT: &str = ".\0await";
const OWN: char = '\u{2}';
const TAKEN: char = '\u{5}';

type Result<T> = std::result::Result<T, Stop>;

#[derive(Clone, Debug)]
pub enum Stop {
    Fills(String),
    Inlines(functions::Key, Reason),
    Keeps(String),
    Outdated(String, Reason),
    OwnsJob,
    Reason(Reason),
    Shares((FileId, SymbolId), &'static str),
    Throws,
}

impl Stop {
    fn is_like(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Reason(own), Self::Reason(other)) => own.is_like(other),
            (Self::Inlines(key, own), Self::Inlines(other_key, other)) => {
                key == other_key && own.is_like(other)
            }
            _ => false,
        }
    }

    fn outside(self) -> Self {
        match self {
            Self::Reason(reason) => Self::Reason(reason.outside()),
            stop => stop,
        }
    }

    fn reason(self) -> Reason {
        match self {
            Self::Fills(place) => format!("sets a property of `{place}`").into(),
            Self::Inlines(_, reason) | Self::Outdated(_, reason) => reason,
            Self::Keeps(place) => format!("changes `{place}`").into(),
            Self::OwnsJob => "changes the job".into(),
            Self::Reason(reason) => reason,
            Self::Shares(_, reason) => reason.into(),
            Self::Throws => THROWS.into(),
        }
    }
}

pub struct Translation {
    pub parameter: String,
    pub output: String,
    pub body: String,
    pub is_expression: bool,
    pub waits: bool,
    pub helpers: Vec<Helper>,
    pub states: Vec<State>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Constant {
    pub index: NodeIndex,
    pub file: FileId,
    pub symbol: Option<SymbolId>,
}

fn constant_call(index: NodeIndex, place: &Resolved) -> Option<String> {
    let (file, symbol) = match place {
        Resolved::Local(file, symbol) => (*file, symbol.index().to_string()),
        Resolved::Default(file) => (*file, "default".into()),
        _ => return None,
    };
    Some(format!("{CONSTANT}{index}_{file}_{symbol}()"))
}

pub fn constants(code: &str) -> Vec<(String, Constant)> {
    let mut found: Vec<(String, Constant)> = Vec::new();
    for part in code.split(CONSTANT).skip(1) {
        let Some((name, _)) = part.split_once("()") else {
            continue;
        };
        let call = format!("{CONSTANT}{name}()");
        let mut parts = name.split('_');
        let mut number = || parts.next()?.parse().ok();
        if let (Some(index), Some(file)) = (number(), number())
            && !found.iter().any(|(own, _)| *own == call)
        {
            let symbol = number().map(SymbolId::from_usize);
            found.push((
                call,
                Constant {
                    index,
                    file,
                    symbol,
                },
            ));
        }
    }
    found
}

impl Translation {
    pub fn closure(&self, args: &str) -> Option<String> {
        if !self.is_expression
            || self.waits
            || self.body.contains(")?")
            || self.body.len() >= MAX_CLOSURE_LENGTH
        {
            return None;
        }
        Some(match self.parameter.as_str() {
            "_" => format!("|_| {}", self.body),
            parameter => format!("|{parameter}: {args}| {}", self.body),
        })
    }
}

#[derive(Clone, Debug)]
struct Term {
    code: String,
    kind: Kind,
    constant: Value,
    known: Value,
    is_count: bool,
    is_place: bool,
}

impl Term {
    fn new(code: impl Into<String>, kind: Kind) -> Self {
        Self {
            code: code.into(),
            kind,
            constant: Value::Null,
            known: Value::Null,
            is_count: false,
            is_place: false,
        }
    }

    fn place(code: impl Into<String>, kind: Kind) -> Self {
        Self {
            is_place: true,
            ..Self::new(code, kind)
        }
    }

    fn constant(value: Value) -> Self {
        Self {
            constant: value,
            ..Self::new("", Kind::Constant)
        }
    }

    fn undefined() -> Self {
        Self::new("None", Kind::Undefined)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Sink {
    Cause,
    Json,
    Log,
}

#[derive(Clone, Debug, Default)]
struct Mode {
    fills_output: bool,
    throws: bool,
    owns_job: bool,
    kept: Option<String>,
    copied: BTreeSet<String>,
    reserved: BTreeSet<String>,
    inlined: BTreeMap<functions::Key, Reason>,
    is_inline: bool,
    shared: BTreeSet<(FileId, SymbolId)>,
}

impl Mode {
    fn names(&self, own: &str) -> HashSet<String> {
        let own = [own.to_string()].into_iter();
        own.chain(self.reserved.iter().cloned()).collect()
    }
}

#[derive(Clone, Debug)]
enum Local<'a> {
    Function(Source<'a>),
    Outdated(Reason),
    OwnFunction(Source<'a>),
    Term(Term),
    Unavailable(Reason),
}

#[derive(Clone)]
struct Translator<'t, 'a> {
    project: &'t Project<'a>,
    graph: &'t Graph,
    file: FileId,
    environment: &'t [(String, Value)],
    checked: Option<&'t Value>,
    locals: HashMap<SymbolId, Local<'a>>,
    aliases: HashMap<SymbolId, Target>,
    stored: HashSet<u32>,
    functions: Functions,
    states: States,
    root: &'static str,
    request: Option<String>,
    owner: Option<Value>,
    chosen: Option<(Span, Value)>,
    is_entry: bool,
    decides_user: bool,
    owns_file: bool,
    names: HashSet<String>,
    lent: HashSet<String>,
    given: HashMap<String, Given>,
    variables: HashSet<String>,
    copies: HashSet<String>,
    origins: Vec<(String, String)>,
    begun: HashSet<Span>,
    reassigned: HashSet<String>,
    changed: HashSet<String>,
    captures: Option<Captures>,
    filled: HashSet<String>,
    first: Vec<String>,
    mode: Mode,
    changes: bool,
    ran_task: bool,
    is_in_loop: bool,
    dropping: Option<Span>,
    is_in_callback: bool,
    again: Option<SymbolId>,
    is_nested: bool,
    keeps_values: bool,
    sink: Option<Sink>,
    made: BTreeMap<SymbolId, Made<'a>>,
    moved: BTreeMap<u32, Vec<Moved>>,
    parts: BTreeMap<String, SymbolId>,
    jumps: Jumps,
    answers: Answers,
    depth: usize,
    tries: usize,
    tried: HashMap<Tried, Result<Term>>,
    open_call: Option<OpenCall<'t, 'a>>,
}

type Now = ([bool; 5], Option<Sink>);
type Tried = (FileId, Span, Now);

#[derive(Clone)]
struct OpenCall<'t, 'a> {
    call: Span,
    inner: Option<Rc<Prepared<'t, 'a>>>,
}

struct Prepared<'t, 'a> {
    inner: Translator<'t, 'a>,
    source: Source<'a>,
    names: HashSet<String>,
    state: Now,
    is_try: bool,
}

#[derive(Clone, Default)]
struct Jumps {
    can_break: bool,
    can_continue: bool,
    drops_missing: bool,
    skips: Option<String>,
    collects: Option<String>,
    labels: Vec<(String, String)>,
    tries: Option<InTry>,
}

#[derive(Clone, Default)]
struct InTry {
    in_switch: bool,
    is_last: bool,
    left: Option<String>,
}

impl Jumps {
    fn in_loop(&self) -> Self {
        Self {
            can_break: true,
            can_continue: true,
            skips: None,
            tries: None,
            ..self.clone()
        }
    }

    fn in_switch(&self) -> Self {
        let tries = self.tries.clone().map(|own| InTry {
            in_switch: true,
            ..own
        });
        Self {
            can_break: false,
            tries,
            ..self.clone()
        }
    }

    fn in_callback(collects: Option<String>) -> Self {
        Self {
            collects,
            ..Self::default()
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Captures {
    can_change: bool,
    given: Option<Span>,
    is_late: bool,
    is_renewed: bool,
    later: Option<Span>,
    outer: BTreeSet<SymbolId>,
    taken: BTreeMap<String, Capture>,
}

#[derive(Clone, Debug)]
struct Capture {
    code: String,
    is_copied: bool,
    kind: Option<Kind>,
    symbol: SymbolId,
}

enum Part<'e, 'a> {
    Call(&'e CallExpression<'a>),
    Static(&'e StaticMemberExpression<'a>),
    Computed(&'e ComputedMemberExpression<'a>),
}

fn part<'e, 'a>(expression: &'e Expression<'a>) -> Option<Part<'e, 'a>> {
    Some(match expression.get_inner_expression() {
        Expression::CallExpression(call) => Part::Call(call),
        Expression::StaticMemberExpression(member) => Part::Static(member),
        Expression::ComputedMemberExpression(member) => Part::Computed(member),
        Expression::ChainExpression(chain) => match &chain.expression {
            ChainElement::CallExpression(call) => Part::Call(call),
            ChainElement::StaticMemberExpression(member) => Part::Static(member),
            ChainElement::ComputedMemberExpression(member) => Part::Computed(member),
            ChainElement::TSNonNullExpression(inner) => return part(&inner.expression),
            ChainElement::PrivateFieldExpression(_) => return None,
        },
        _ => return None,
    })
}

fn stop<T>(reason: impl Into<Reason>) -> Result<T> {
    Err(Stop::Reason(reason.into()))
}

#[derive(Clone, Copy)]
struct Source<'a> {
    is_async: bool,
    parameters: &'a FormalParameters<'a>,
    body: Body<'a>,
    span: Span,
    returns: Option<Span>,
}

impl fmt::Debug for Source<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.span.fmt(f)
    }
}

impl<'a> Source<'a> {
    fn gives(&self) -> Output {
        match self.body {
            Body::Statements(statements) if !functions::returns_value(statements) => Output::Unit,
            _ => Output::FieldValue,
        }
    }

    fn patterns(&self) -> Vec<&'a BindingPattern<'a>> {
        let parameters = &self.parameters.items;
        parameters
            .iter()
            .map(|parameter| &parameter.pattern)
            .collect()
    }
}

#[derive(Clone, Copy)]
enum Body<'a> {
    Value(&'a Expression<'a>),
    Statements(&'a [Statement<'a>]),
}

fn source<'a>(project: &Project<'a>, site: SiteId) -> Option<Source<'a>> {
    source_of(project.kind(site))
}

fn source_of(node: AstKind<'_>) -> Option<Source<'_>> {
    match node {
        AstKind::ArrowFunctionExpression(arrow) => Some(Source {
            span: arrow.span,
            returns: arrow
                .return_type
                .as_ref()
                .map(|own| own.type_annotation.span()),
            is_async: arrow.r#async,
            parameters: &arrow.params,
            body: match &arrow.body {
                ArrowFunctionBody::FunctionBody(body) => Body::Statements(&body.statements),
                body => Body::Value(body.as_expression()?),
            },
        }),
        AstKind::Function(function) if !function.generator => Some(Source {
            span: function.span,
            returns: function
                .return_type
                .as_ref()
                .map(|own| own.type_annotation.span()),
            is_async: function.r#async,
            parameters: &function.params,
            body: Body::Statements(&function.body.as_ref()?.statements),
        }),
        _ => None,
    }
}

pub fn translate(
    project: &Project<'_>,
    graph: &Graph,
    node: &Node,
    signature: &Signature,
    is_positional: bool,
    checked: Option<&Value>,
) -> std::result::Result<Translation, Reason> {
    project.begin();
    translate_again(project, graph, node, signature, is_positional, checked)
}

fn translate_again(
    project: &Project<'_>,
    graph: &Graph,
    node: &Node,
    signature: &Signature,
    is_positional: bool,
    checked: Option<&Value>,
) -> std::result::Result<Translation, Reason> {
    let (Some(site), NodeKind::Function { environment, .. }) = (node.site, &node.kind) else {
        return Err("comes from a package".into());
    };
    let Some(source) = source(project, site) else {
        return Err("is a generator".into());
    };
    let Some(parameters) = parameters(signature.args, signature.output, is_positional) else {
        return Err(format!("takes `{}`", signature.args).into());
    };
    let mut last = Reason::from(format!("returns `{}`", signature.output));
    let can_fill = signature.output == "FieldHookOutput";
    for output in Output::candidates(signature) {
        let allowed = (signature.can_throw, !signature.is_sync);
        let attempt = attempts(allowed, can_fill, |mode| {
            let output_type = match mode.fills_output {
                true => signature.output,
                false => output.rust(),
            };
            let output_type = match mode.throws {
                true => format!("Result<{output_type}>"),
                false => output_type.into(),
            };
            let mut translator = Translator {
                environment,
                checked,
                request: request_in(&parameters),
                is_entry: true,
                decides_user: signature.args == "AuthorizeMcpArgs",
                owns_file: signature.args == "BeforeOperationArgs",
                ..Translator::new(
                    project,
                    graph,
                    project.sites[site].file,
                    parameters.name,
                    mode,
                )
            };
            let (body, is_expression) = translator.function(&source, &parameters, *output)?;
            let helpers = translator.helpers(&body);
            Ok(Translation {
                states: translator.states_of(&body, &helpers),
                helpers,
                parameter: translator.parameter(&parameters, &body),
                output: output_type,
                waits: waits(&body),
                body,
                is_expression,
            })
        });
        match attempt {
            Ok(mut translation) if project.work.get() <= MAX_WORK => {
                translation.body = finished(&translation.body);
                if signature.args == "FieldTransformArgs" {
                    translation.parameter = translation.parameter.replace("mut ", "");
                    for place in ["args.data", "args.sibling_doc", "args.value"] {
                        translation.body = passed(&translation.body, place);
                    }
                }
                let block = translation.body.strip_prefix("{\n");
                if let Some(block) = block.and_then(|block| block.strip_suffix("\n}"))
                    && is_whole(block)
                {
                    translation.body = block.into();
                    translation.is_expression = false;
                }
                for helper in &mut translation.helpers {
                    helper.body = finished(&helper.body);
                }
                return Ok(translation);
            }
            Ok(_) => last = TOO_MUCH_WORK.into(),
            Err(reason) => last = reason,
        }
    }
    Err(last)
}

pub fn configured<'a>(
    project: &Project<'a>,
    graph: &Graph,
    file: FileId,
    expression: &Expression<'a>,
    output: Output,
    is_opposite: bool,
) -> std::result::Result<Translation, Reason> {
    project.begin();
    let mut throws = false;
    let mut attempt = |is_direct: bool| {
        attempts((true, false), false, |mode| {
            throws = mode.throws;
            let mut translator = Translator::new(project, graph, file, "args", mode);
            let code = match (is_opposite, is_direct) {
                (true, _) => {
                    let condition = translator.condition(expression)?.negate().into_code();
                    translator.leaf(condition)
                }
                (_, true) => translator.direct(expression, output)?,
                _ => translator.output(expression, output)?,
            };
            translator.at_start(code)
        })
    };
    let mut translation = attempt(true).or_else(|_| attempt(false))?;
    let body = finished(&translation.body);
    translation.body = match translation.is_expression {
        true if throws => blocks::or_exit(&body),
        true => body,
        false if throws => format!("run(|| -> Result<_> {{\n{body}\n}}).or_exit()"),
        false if body.contains("return ") => format!("run(|| {{\n{body}\n}})"),
        false => format!("{{\n{body}\n}}"),
    };
    Ok(translation)
}

#[derive(Clone, Copy)]
pub enum Check<'a> {
    Steps(&'a Statement<'a>),
    Value(&'a Expression<'a>),
}

pub fn checked<'a>(
    project: &Project<'a>,
    graph: &Graph,
    file: FileId,
    check: Check<'a>,
) -> Option<Translation> {
    project.begin();
    let mut throws = false;
    let translation = attempts((true, false), false, |mode| {
        throws = mode.throws;
        let mut translator = Translator::new(project, graph, file, "args", mode);
        let code = match check {
            Check::Steps(statement) => {
                translator.statements(std::slice::from_ref(statement), Some(Output::Unit), None)?
            }
            Check::Value(value) => translator.output(value, Output::FieldValue)?,
        };
        translator.at_start(code)
    });
    let mut translation = translation.ok()?;
    if !throws && !translation.body.contains("process::exit(") {
        return None;
    }
    translation.body = finished(&translation.body);
    if matches!(check, Check::Value(_)) {
        let body = &translation.body;
        translation.body = match blocks::first_failing(body) {
            Some(call) => format!("{call}?;"),
            None => format!("run(|| -> Result<_> {{\n{body}\n}})?;"),
        };
    }
    Some(translation)
}

fn request_in(parameters: &Parameters) -> Option<String> {
    parameters.places.iter().find_map(|(place, kind)| {
        let own = match kind {
            Kind::Request => "",
            Kind::Fields(fields) => fields.iter().find(|(name, ..)| *name == "req")?.1,
            _ => return None,
        };
        Some(format!("{}{place}{own}", parameters.name))
    })
}

fn without_run(mut body: String) -> String {
    const START: &str = "run_async(async {";
    const END: &str = "})";
    let is_name = |name: &str| {
        let mut letters = name.chars();
        letters.all(|letter| letter.is_alphanumeric() || letter == '_')
    };
    let mut from = 0;
    while let Some(at) = body[from..].find(START) {
        let start = from + at;
        from = start + START.len();
        if let Some(end) = body[from..].find(END)
            && let Some(name) = body[from..from + end].trim().strip_suffix(WAIT)
            && is_name(name)
        {
            let name = name.to_string();
            body.replace_range(start..from + end + END.len(), &name);
        }
    }
    body
}

fn finished(body: &str) -> String {
    let mut body = without_run(body.replace(LATER_WAIT, WAIT).replace(OWN, ""));
    for (call, _) in constants(&body) {
        body = passed(&body, &call);
    }
    let is_name = |name: &str| {
        let mut letters = name.chars();
        name != "_" && letters.all(|letter| letter.is_alphanumeric() || letter == '_')
    };
    let lines = body.split('\n').filter_map(|line| {
        let declared = line.trim_start().strip_prefix("let ");
        match declared.and_then(|declared| declared.split_once(" = ")) {
            Some((name, value)) if is_name(name) && places(&body, name).nth(1).is_none() => {
                let copied = value.strip_suffix(".clone();");
                let is_copy = copied.is_some_and(|value| value.split('.').all(is_name));
                (!is_copy).then(|| line.replacen(name, "_", 1))
            }
            _ => Some(line.into()),
        }
    });
    let body = lines.collect::<Vec<_>>().join("\n");
    match value_at_end(&body) {
        Some(short) => short,
        None => body,
    }
}

fn value_at_end(body: &str) -> Option<String> {
    let (start, name) = body.rsplit_once(";\n")?;
    let (start, value) = start.rsplit_once(&format!("let {name} = "))?;
    let is_own_line = start.is_empty() || start.ends_with('\n');
    (is_own_line && !value.contains(';') && places(value, name).next().is_none())
        .then(|| format!("{start}{value}"))
}

fn attempts(
    (can_throw, can_wait): (bool, bool),
    can_fill: bool,
    mut attempt: impl FnMut(Mode) -> Result<Translation>,
) -> std::result::Result<Translation, Reason> {
    let mut mode = Mode::default();
    let mut first = None;
    loop {
        match attempt(mode.clone()) {
            Ok(translation) if translation.waits && !(mode.throws && can_wait) => match can_wait {
                true => mode.throws = true,
                false => return Err("waits in a function that cannot wait".into()),
            },
            Ok(translation) => {
                if let Some(name) = hidden_function(&translation.body, &mode.reserved) {
                    mode.reserved.insert(name.into());
                    continue;
                }
                let copied = changed_later(&translation.body)
                    .filter(|name| !mode.copied.contains(name))
                    .or_else(|| moved_early(&translation.body, &mode.copied));
                match copied {
                    Some(name) if mode.copied.insert(name.clone()) => {}
                    _ => return Ok(translation),
                }
            }
            Err(Stop::Throws) if !mode.throws && can_throw => mode.throws = true,
            Err(Stop::Fills(_)) if can_fill && !mode.fills_output => mode.fills_output = true,
            Err(Stop::OwnsJob) if !mode.owns_job => mode.owns_job = true,
            Err(Stop::Keeps(place)) if mode.kept.is_none() => mode.kept = Some(place),
            Err(Stop::Outdated(name, _)) if mode.copied.insert(name.clone()) => {}
            Err(Stop::Shares(place, _)) if mode.shared.insert(place) => {}
            Err(Stop::Inlines(key, reason))
                if !mode.is_inline && !mode.inlined.contains_key(&key) =>
            {
                mode.inlined.insert(key, reason);
            }
            Err(stop) if !mode.is_inline => {
                first = Some(stop.reason());
                mode = Mode {
                    is_inline: true,
                    ..Mode::default()
                }
            }
            Err(stop) => return Err(first.unwrap_or_else(|| stop.reason())),
        }
    }
}

fn hidden_function(code: &str, reserved: &BTreeSet<String>) -> Option<&'static str> {
    let functions = JS_FUNCTIONS.iter().chain(&["field", "json_response"]);
    let others = functions.filter(|name| !reserved.contains(**name));
    others.copied().find(|name| {
        let mut is_variable = false;
        let mut calls = 0;
        for at in places(code, name) {
            let (before, after) = (&code[..at], &code[at + name.len()..]);
            let is_own = [format!("let {name} = "), format!("let mut {name} = ")]
                .iter()
                .any(|binding| before.ends_with(binding.as_str()));
            match after.starts_with('(') {
                true if is_own => calls += 1,
                true => calls += 2,
                false => is_variable = true,
            }
        }
        is_variable && calls > 1
    })
}

fn changed_later(code: &str) -> Option<String> {
    code.match_indices("let ").find_map(|(at, _)| {
        let (line, rest) = code[at + 4..].split_once('\n')?;
        let (name, value) = line.split_once(" = ")?;
        let value = value.strip_suffix(';')?;
        let is_of_file = value.starts_with(FILE_PART) && value.ends_with(".as_str())");
        if is_of_file {
            let last = places(rest, name).last()?;
            let is_changed = ["args.change_file(", "args.set_file("]
                .iter()
                .any(|change| rest[..last].contains(change));
            return is_changed.then(|| name.to_string());
        }
        let (root, path) = value.split_once(".prop(")?;
        let is_place = path.split(").prop(").all(|key| !key.contains(['(', ' ']))
            && !name.contains([':', ' ']);
        let last = places(rest, name).last()?;
        (is_place && loops::is_changed_in(&rest[..last], root)).then(|| name.to_string())
    })
}

fn moved_early(code: &str, copied: &BTreeSet<String>) -> Option<String> {
    let is_name = |letter: char| letter.is_alphanumeric() || letter == '_';
    let moved = code.match_indices(".with").filter_map(|(at, _)| {
        let rest = &code[at + ".with".len()..];
        let before = code[..at].trim_end();
        let start = before
            .rfind(|letter| !is_name(letter))
            .map_or(0, |end| end + 1);
        let start = match before[..start].strip_suffix("args.") {
            Some(before) => before.len(),
            None => start,
        };
        let is_place = start < before.len() && !before[..start].ends_with(['.', ':', '"']);
        let is_moved = rest.starts_with(['(', '_']) && !rest.starts_with("(|");
        (is_place && is_moved).then(|| (&before[start..], start, at))
    });
    let taken = [(" = ", ';'), ("Value::from(", ')')];
    let renamed = taken.into_iter().flat_map(|(before, after)| {
        code.match_indices(before).filter_map(move |(at, _)| {
            let start = at + before.len();
            let value = code[start..].split_once(after)?.0;
            let own = value.strip_prefix("args.").unwrap_or(value);
            let is_place = own.chars().all(is_name);
            is_place.then_some((value, start, start + value.len()))
        })
    });
    let listed = code.match_indices("\", [").flat_map(|(at, before)| {
        let start = at + before.len();
        let list = &code[start..start + statement_end(&code[start..])];
        let items = list.match_indices(is_name).filter_map(move |(at, _)| {
            let is_start = at == 0 || list[..at].ends_with(", ");
            let item = is_start.then(|| list[at..].split(|letter| !is_name(letter)).next())??;
            let end = at + item.len();
            let is_whole = end == list.len() || list[end..].starts_with(", ");
            is_whole.then_some((item, start + at, start + end))
        });
        items.collect::<Vec<_>>()
    });
    moved
        .chain(renamed)
        .chain(listed)
        .find_map(|(place, start, end)| {
            let is_moved = is_repeated(&code[..start], place) || {
                let line = code[..start].rsplit('\n').next().unwrap_or_default();
                let rest = &code[end..];
                let later = match line.trim_start().starts_with("return ") {
                    true => &rest[..statement_end(rest)],
                    false => rest,
                };
                places(&reached(later), place).next().is_some()
            };
            (is_moved && !copied.contains(place)).then(|| place.to_string())
        })
}

fn is_repeated(before: &str, place: &str) -> bool {
    let declaration = [format!("let {place} = "), format!("let mut {place}")];
    let declared = declaration.iter().filter_map(|line| before.rfind(line));
    let inner = &before[declared.max().unwrap_or(0)..];
    let mut open = Vec::new();
    for (at, letter) in letters(inner) {
        match letter {
            '(' => {
                let rest = inner[at + 1..].trim_start();
                open.push(rest.starts_with('|') || rest.starts_with("move |"));
            }
            '{' => {
                let line = inner[..at].rsplit('\n').next().unwrap_or_default();
                let line = line.trim_start();
                let is_loop = ["for ", "while ", "loop "]
                    .iter()
                    .any(|own| line.starts_with(own));
                open.push(is_loop || line.trim_end().ends_with('|'));
            }
            '[' => open.push(false),
            ')' | '}' | ']' => {
                open.pop();
            }
            _ => {}
        }
    }
    open.contains(&true)
}

fn reached(code: &str) -> String {
    let mut kept = String::new();
    let mut depth = 0;
    let mut is_skipped = false;
    for (at, letter) in letters(code) {
        depth += match letter {
            '(' | '{' | '[' => 1,
            ')' | '}' | ']' => -1,
            _ => 0,
        };
        if letter == '}' && depth == if is_skipped { 0 } else { -1 } {
            is_skipped = code[at + 1..].trim_start().starts_with("else");
        }
        depth = depth.max(0);
        if !is_skipped {
            kept.push(letter);
        }
    }
    kept
}

fn letters(code: &str) -> impl Iterator<Item = (usize, char)> {
    let mut is_text = false;
    let mut is_escaped = false;
    code.char_indices().filter(move |(_, letter)| {
        let was_text = is_text;
        match (letter, is_escaped) {
            ('\\', false) => {
                is_escaped = is_text;
                return !was_text;
            }
            ('"', false) => is_text = !is_text,
            _ => {}
        }
        is_escaped = false;
        !was_text && !is_text
    })
}

fn statement_end(code: &str) -> usize {
    let mut depth = 0;
    let end = code.find(|letter| {
        depth += match letter {
            '(' | '{' | '[' => 1,
            ')' | '}' | ']' => -1,
            _ => 0,
        };
        depth < 0 || (depth == 0 && letter == ';')
    });
    end.unwrap_or(code.len())
}

fn scope_of(code: &str, name: &str) -> String {
    let again = [
        format!("let mut {name} = "),
        format!("let mut {name}: "),
        format!("let {name} = "),
    ];
    let mut text = String::new();
    let mut depth = 0;
    let mut hidden: Option<(usize, i32)> = None;
    for (at, letter) in code.char_indices() {
        if hidden.is_none() && again.iter().any(|start| code[at..].starts_with(start)) {
            hidden = Some((at + statement_end(&code[at..]), depth));
        }
        let is_hidden = hidden.is_some_and(|(start, _)| at >= start);
        if is_hidden && hidden.is_some_and(|(_, outer)| outer == 0) {
            break;
        }
        depth += match letter {
            '(' | '{' | '[' => 1,
            ')' | '}' | ']' => -1,
            _ => 0,
        };
        if depth < 0 {
            break;
        }
        if is_hidden && hidden.is_some_and(|(_, outer)| depth < outer) {
            hidden = None;
        } else if !is_hidden {
            text.push(letter);
        }
    }
    text
}

fn without_changes(code: &str, name: &str) -> String {
    let declaration = format!("let mut {name} = ");
    if code.matches(&declaration).count() + code.matches(&format!("let mut {name}: ")).count() < 2 {
        return code.into();
    }
    let mut parts = code.split_inclusive(&declaration);
    let mut code = parts.next().unwrap_or_default().to_string();
    let rest: Vec<&str> = parts.collect();
    for at in 0..rest.len() {
        let after = rest[at..].concat();
        let after = &scope_of(&after[statement_end(&after)..], name);
        if !loops::is_changed_in(after, name) && !after.contains(&format!("&mut {name}")) {
            let kept = code.len() - declaration.len();
            code.replace_range(kept.., &format!("let {name} = "));
        }
        code.push_str(rest[at]);
    }
    code
}

fn ends(statements: &[Statement<'_>]) -> bool {
    matches!(
        statements.last(),
        Some(
            Statement::BreakStatement(_)
                | Statement::ContinueStatement(_)
                | Statement::ReturnStatement(_)
                | Statement::ThrowStatement(_)
        )
    )
}

fn filled(code: &str) -> Option<String> {
    let lines: Vec<&str> = code.lines().collect();
    let (last, changes) = lines.split_last()?;
    let mut output = String::from("FieldHookOutput::default()");
    for line in changes {
        output += line.strip_prefix("output = output")?.strip_suffix(';')?;
    }
    match *last {
        "output" => Some(output),
        "Ok(output)" => Some(format!("Ok({output})")),
        _ => None,
    }
}

fn can_fail(code: &str) -> bool {
    let mut is_quoted = false;
    let mut letters = code.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' if is_quoted => {
                letters.next();
            }
            '"' => is_quoted = !is_quoted,
            '?' if !is_quoted => return true,
            _ => {}
        }
    }
    false
}

fn waits(code: &str) -> bool {
    code.contains(WAIT)
}

fn inside(code: &str) -> Option<&str> {
    code.strip_prefix("{\n")?.strip_suffix("\n}")
}

fn passed(code: &str, name: &str) -> String {
    let mut code = code.to_string();
    for before in ["(", ", "] {
        for after in [")", ","] {
            code = code.replace(
                &format!("{before}&{name}{after}"),
                &format!("{before}{name}{after}"),
            );
        }
    }
    code
}

fn is_one_expression(code: &str) -> bool {
    let mut depth = 0;
    let mut has_ended = false;
    code.lines().all(|line| {
        let line = line.trim();
        let is_more = has_ended && depth == 0 && !line.starts_with(['.', ')', ']', '}', '?']);
        for letter in line.chars() {
            depth += match letter {
                '(' | '{' | '[' => 1,
                ')' | '}' | ']' => -1,
                _ => 0,
            };
        }
        has_ended = true;
        !is_more && !(depth == 0 && line.ends_with(';'))
    })
}

pub fn is_whole(code: &str) -> bool {
    let mut depth = 0;
    code.chars().all(|letter| {
        depth += match letter {
            '(' | '{' => 1,
            ')' | '}' => -1,
            _ => 0,
        };
        depth >= 0
    })
}

fn places(code: &str, name: &str) -> impl Iterator<Item = usize> {
    let is_letter = |letter: char| letter.is_alphanumeric() || letter == '_';
    code.match_indices(name)
        .map(|(at, _)| at)
        .filter(move |at| {
            let (before, after) = (&code[..*at], &code[at + name.len()..]);
            let is_part = before.ends_with('.') && !before.ends_with("..");
            !is_part && !before.ends_with(is_letter) && !after.starts_with(is_letter)
        })
}

pub fn mentions(code: &str, name: &str) -> bool {
    places(code, name).next().is_some()
}

pub fn replaced(code: &str, name: &str, new: &str) -> String {
    let mut text = String::new();
    let mut end = 0;
    for at in places(code, name) {
        text.push_str(&code[end..at]);
        text.push_str(new);
        end = at + name.len();
    }
    text + &code[end..]
}

impl<'t, 'a> Translator<'t, 'a> {
    fn new(
        project: &'t Project<'a>,
        graph: &'t Graph,
        file: FileId,
        root: &'static str,
        mode: Mode,
    ) -> Self {
        Self {
            project,
            graph,
            file,
            environment: &[],
            checked: None,
            locals: HashMap::new(),
            aliases: HashMap::new(),
            stored: HashSet::new(),
            functions: Functions::new(),
            states: project.states.clone(),
            root,
            request: None,
            owner: None,
            chosen: None,
            is_entry: false,
            decides_user: false,
            owns_file: false,
            names: mode.names(root),
            lent: HashSet::new(),
            given: HashMap::new(),
            variables: HashSet::new(),
            copies: HashSet::new(),
            origins: Vec::new(),
            begun: HashSet::new(),
            reassigned: HashSet::new(),
            changed: HashSet::new(),
            captures: None,
            filled: HashSet::new(),
            first: Vec::new(),
            mode,
            changes: false,
            ran_task: false,
            is_in_loop: false,
            dropping: None,
            is_in_callback: false,
            again: None,
            is_nested: false,
            keeps_values: false,
            sink: None,
            made: BTreeMap::new(),
            moved: BTreeMap::new(),
            parts: BTreeMap::new(),
            jumps: Jumps::default(),
            answers: Answers::default(),
            depth: 0,
            tries: 0,
            tried: HashMap::new(),
            open_call: None,
        }
    }

    fn at_start(&mut self, code: String) -> Result<Translation> {
        let code = self.with_first(code);
        let code = self.with_changes(code);
        if states::has_state(&code) {
            return stop("uses a value which changes");
        }
        let code = self.with_functions(code);
        let mut helpers = self.helpers(&code);
        let states = self.states_of(&code, &helpers);
        for helper in &mut helpers {
            helper.body = finished(&helper.body);
        }
        Ok(Translation {
            states,
            helpers,
            parameter: String::new(),
            output: String::new(),
            waits: waits(&code),
            is_expression: is_one_expression(&code),
            body: code,
        })
    }

    fn parameter(&self, parameters: &Parameters, body: &str) -> String {
        match (mentions(body, parameters.name), self.changes) {
            (false, _) => "_".into(),
            (true, false) => parameters.name.into(),
            (true, true) => format!("mut {}", parameters.name),
        }
    }

    fn function(
        &mut self,
        source: &Source<'a>,
        parameters: &Parameters,
        output: Output,
    ) -> Result<(String, bool)> {
        if source.parameters.rest.is_some() {
            return stop("has rest parameters");
        }
        for (at, parameter) in source.parameters.items.iter().enumerate() {
            let term = parameters
                .places
                .get(at)
                .map(|(code, kind)| Term::place(format!("{}{code}", parameters.name), *kind));
            let term = match (term, self.checked) {
                (Some(term), Some(schema)) if term.kind == Kind::Json => {
                    Some(self.with_dates(term, schema))
                }
                (term, _) => term,
            };
            let term = match term {
                Some(term) => Ok(term),
                None => stop("takes more parameters"),
            };
            let term = match &parameter.initializer {
                Some(default) => {
                    term.and_then(|term| self.with_default(term, default, &parameter.pattern))
                }
                None => term,
            };
            self.bind(&parameter.pattern, term);
        }
        match source.body {
            Body::Value(expression) => {
                let code = self.output(expression, output)?;
                let code = self.with_changes(self.with_first(code));
                let has_state = states::has_state(&code);
                let code = self.with_functions(self.with_locks(code)?);
                if has_state || self.functions.values().any(|function| !function.is_shared) {
                    return Ok((code, false));
                }
                Ok(match inside(&code) {
                    Some(block) => (block.into(), false),
                    None => (code, true),
                })
            }
            Body::Statements(statements) => {
                let code = self.block(statements, Some(output))?;
                let code = self.with_changes(self.with_first(code));
                let code = self.with_functions(self.with_locks(code)?);
                let is_expression =
                    matches!(statements, [Statement::ReturnStatement(_)]) && !code.contains('\n');
                Ok((code, is_expression))
            }
        }
    }

    fn with_changes(&self, mut code: String) -> String {
        for name in &self.changed {
            let taken = format!("let {name} = {name}.clone();");
            let each = format!("for {name} in ");
            let declared: Vec<String> = code
                .split('\n')
                .map(|line| match line.split_once(&each) {
                    _ if line == taken => line.into(),
                    Some((start, list))
                        if !list.starts_with("&mut ") && !list.contains("_mut(") =>
                    {
                        format!("{start}for mut {name} in {list}")
                    }
                    _ => line.replace(&format!("let {name} = "), &format!("let mut {name} = ")),
                })
                .collect();
            code = declared
                .join("\n")
                .replace(&format!("let {name}: "), &format!("let mut {name}: "))
                .replace(&format!("Err({name}) =>"), &format!("Err(mut {name}) =>"))
                .replace(
                    &format!("let Ok({name}) ="),
                    &format!("let Ok(mut {name}) ="),
                )
                .replace(
                    &format!("let Err({name}) ="),
                    &format!("let Err(mut {name}) ="),
                );
            code = without_changes(&code, name);
        }
        if self.mode.fills_output {
            code = match filled(&code) {
                Some(code) => code,
                None => format!("let mut output = FieldHookOutput::default();\n{code}"),
            };
        }
        match self.mode.owns_job {
            true => {
                let name = if self.changed.contains("job") {
                    "mut job"
                } else {
                    "job"
                };
                format!("let {name} = Document::clone(&{OUTER_JOB});\n{code}")
            }
            false => code,
        }
    }

    fn at_present(&self, term: Term) -> Term {
        let Some(rest) = term.code.strip_prefix(OUTER_JOB) else {
            return term;
        };
        match (self.mode.owns_job, self.ran_task) {
            (true, _) => Term {
                code: format!("job{rest}"),
                kind: match rest {
                    "" => Kind::Document,
                    _ => term.kind,
                },
                ..term
            },
            (false, true) => Term {
                code: format!("args.tasks.job(){rest}"),
                is_place: false,
                ..term
            },
            (false, false) => term,
        }
    }

    fn with_default(
        &mut self,
        term: Term,
        default: &Expression<'a>,
        pattern: &BindingPattern<'a>,
    ) -> Result<Term> {
        let is_taken_apart = matches!(pattern, BindingPattern::ObjectPattern(_));
        match term.kind {
            _ if is_taken_apart && is_empty_object(default) => Ok(term),
            _ => {
                self.check_gap_default(pattern)?;
                self.or_default(term, default)
            }
        }
    }

    fn or_default(&mut self, term: Term, default: &Expression<'a>) -> Result<Term> {
        match term.kind {
            Kind::Json | Kind::Owned | Kind::Scalar => {
                let default = self.value(default)?;
                if self.acts_on_need(&default.code) {
                    let own = self.json_option(&term, false)?;
                    let default = self.json_option(&default, false)?;
                    let code = format!(
                        "(match {} {{\nNone => {},\nvalue => value,\n}})",
                        values::bare(&own),
                        values::bare(&default)
                    );
                    return Ok(Term::new(code, Kind::Owned));
                }
                let default = self.by_reference(&default)?;
                Ok(Term::new(
                    format!("{}.given_or({default})", term.code),
                    Kind::Owned,
                ))
            }
            Kind::Undefined => self.value(default),
            Kind::MaybeDate(Nothing::Null) => Ok(term),
            Kind::MaybeDate(_)
            | Kind::MaybeDrizzle
            | Kind::MaybeLink
            | Kind::MaybeMap
            | Kind::MaybeSet
            | Kind::MaybeSql
            | Kind::MaybeTransaction
            | Kind::Optional => {
                let default = match is_empty_object(default) {
                    true => Term::undefined(),
                    false => self.value(default)?,
                };
                let is_certain = term.kind == Kind::MaybeDate(Nothing::Undefined);
                match maybe::first_of(&term, &default) {
                    _ if default.is_nothing() => Ok(term),
                    Some(term) if is_certain => Ok(term),
                    _ => stop("gives a default to a value that can also be `null`"),
                }
            }
            _ => Ok(term),
        }
    }

    fn bind(&mut self, pattern: &BindingPattern<'a>, term: Result<Term>) {
        match pattern {
            BindingPattern::BindingIdentifier(identifier) => {
                let symbol = identifier.symbol_id();
                let scoping = self.project.files[self.file].semantic.scoping();
                let local = match term {
                    Ok(term) if scoping.symbol_is_mutated(symbol) || self.is_fresh_part(symbol) => {
                        let checked = self.check_bound(symbol);
                        let name = identifier.name.as_str();
                        match checked.and_then(|()| self.own_variable(name, &term)) {
                            Ok(term) => Local::Term(term),
                            Err(stop) => Local::Unavailable(stop.reason()),
                        }
                    }
                    Ok(term) => match self.copied(identifier, term) {
                        Ok(term) => Local::Term(term),
                        Err(stop) => Local::Unavailable(stop.reason()),
                    },
                    Err(stop) => Local::Unavailable(stop.reason()),
                };
                if let Some(captures) = &mut self.captures {
                    captures.outer.remove(&symbol);
                }
                let shown = format!("{local:?}");
                let before = self.locals.insert(symbol, local);
                if before.is_some_and(|before| format!("{before:?}") != shown) {
                    self.tried.clear();
                }
            }
            BindingPattern::ObjectPattern(pattern) => {
                let source = term.map_err(Stop::reason);
                for property in &pattern.properties {
                    let term = match (&source, json::key(&property.key)) {
                        (Ok(term), Some(key)) => self.member(term, &key),
                        (Err(reason), _) => stop(reason.clone()),
                        (_, None) => stop("has a computed key"),
                    };
                    self.bind(&property.value, term);
                }
                if let Some(rest) = &pattern.rest {
                    let names = pattern.properties.iter();
                    let names = names.map(|property| json::key(&property.key)).collect();
                    let term = match (&source, names) {
                        (Ok(term), Some(names)) => self.other_properties(term, names),
                        (Err(reason), _) => stop(reason.clone()),
                        (_, None) => stop("has a computed key"),
                    };
                    let term = term.map(|term| self.kept(&rest.argument, term));
                    self.bind(&rest.argument, term);
                }
            }
            BindingPattern::AssignmentPattern(pattern) => {
                let term = term
                    .and_then(|term| self.with_default(term, &pattern.right, &pattern.left))
                    .and_then(|term| self.with_own_default(pattern, term));
                self.bind(&pattern.left, term);
            }
            BindingPattern::ArrayPattern(pattern) => {
                let source = term.map_err(Stop::reason);
                for (at, element) in pattern.elements.iter().enumerate() {
                    if let Some(element) = element.as_binding_pattern() {
                        let term = match &source {
                            Ok(term) => self.computed(term, &Term::constant(at.into())),
                            Err(reason) => stop(reason.clone()),
                        };
                        self.bind(element, term);
                    }
                }
                if let Some(rest) = &pattern.rest {
                    let term = match &source {
                        Ok(term) => self.other_items(term, pattern.elements.len()),
                        Err(reason) => stop(reason.clone()),
                    };
                    let term = term.map(|term| self.kept(&rest.argument, term));
                    self.bind(&rest.argument, term);
                }
            }
        }
    }

    fn copied(&mut self, identifier: &BindingIdentifier<'a>, term: Term) -> Result<Term> {
        let name = snake(identifier.name.as_str());
        let is_own = !term.code.contains(['.', '(']);
        if is_own || self.is_in_callback || !self.mode.copied.contains(&name) {
            return Ok(term);
        }
        if self.is_changed(identifier.symbol_id()) {
            return stop(copies::KEPT);
        }
        self.check_bound(identifier.symbol_id())?;
        let mut first = std::mem::take(&mut self.first);
        let term = self.declare_as(identifier.name.as_str(), term, &mut first);
        self.first = first;
        Ok(term)
    }

    fn with_own_default(&mut self, pattern: &AssignmentPattern<'a>, term: Term) -> Result<Term> {
        let is_fixed = term.is_place
            || matches!(term.kind, Kind::Constant | Kind::Undefined)
            || is_empty_object(&pattern.right)
            || self.is_unused(&pattern.left) && !self.acts(&term);
        if is_fixed || self.is_in_callback || self.is_used_at_once(&pattern.left) {
            return Ok(term);
        }
        let mut first = std::mem::take(&mut self.first);
        let term = self.declare(&pattern.left, Ok(term), &mut first);
        self.first = first;
        term
    }

    fn kept(&mut self, pattern: &BindingPattern<'a>, term: Term) -> Term {
        if self.is_in_callback || matches!(term.kind, Kind::Constant | Kind::Undefined) {
            return term;
        }
        let name = self.name(
            pattern
                .get_identifier_name()
                .map_or("rest", |name| name.as_str()),
        );
        self.first.push(format!("let {name} = {};", term.code));
        Term::place(name, term.kind)
    }

    fn nested(&self) -> Self {
        Self {
            project: self.project,
            graph: self.graph,
            file: self.file,
            environment: self.environment,
            checked: None,
            locals: self.locals.clone(),
            aliases: self.aliases.clone(),
            stored: self.stored.clone(),
            functions: self.functions.clone(),
            states: self.states.clone(),
            root: self.root,
            request: self.request.clone(),
            owner: self.owner.clone(),
            chosen: None,
            is_entry: self.is_entry,
            decides_user: self.decides_user,
            owns_file: self.owns_file,
            names: self.names.clone(),
            lent: self.names.clone(),
            given: self.given.clone(),
            variables: self.variables.clone(),
            copies: self.copies.clone(),
            origins: self.origins.clone(),
            begun: HashSet::new(),
            reassigned: self.reassigned.clone(),
            changed: HashSet::new(),
            captures: self.captures.clone(),
            filled: self.filled.clone(),
            first: Vec::new(),
            mode: self.mode.clone(),
            changes: self.changes,
            ran_task: self.ran_task,
            is_in_loop: self.is_in_loop,
            dropping: None,
            is_in_callback: self.is_in_callback,
            again: None,
            is_nested: true,
            keeps_values: self.keeps_values,
            sink: None,
            made: self.made.clone(),
            moved: self.moved.clone(),
            parts: self.parts.clone(),
            jumps: Jumps::default(),
            answers: Answers::default(),
            depth: self.depth + 1,
            tries: self.tries,
            tried: HashMap::new(),
            open_call: None,
        }
    }

    fn absorb(&mut self, inner: Self) {
        self.changes |= inner.changes;
        self.changed.extend(inner.changed);
        self.filled.extend(inner.filled);
        for (key, function) in inner.functions {
            if !function.is_shared {
                self.names.insert(function.name.clone());
            }
            self.functions.insert(key, function);
        }
        if inner.is_nested {
            self.locals = inner.locals;
            self.variables = inner.variables;
            self.reassigned = inner.reassigned;
            self.captures = inner.captures;
            self.ran_task |= inner.ran_task;
        }
    }

    fn state_now(&self) -> Now {
        let own = [
            self.is_in_callback,
            self.keeps_values,
            self.mode.fills_output,
            self.mode.throws,
            self.ran_task,
        ];
        (own, self.sink)
    }

    fn poured<T>(&mut self, sink: Option<Sink>, work: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::replace(&mut self.sink, sink);
        let result = work(self);
        self.sink = outer;
        result
    }

    fn while_called<T>(
        &mut self,
        call: &CallExpression<'a>,
        work: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let open_call = OpenCall {
            call: call.span,
            inner: None,
        };
        let outer = self.open_call.replace(open_call);
        let result = work(self);
        self.open_call = outer;
        result
    }

    fn try_out<T>(&mut self, work: impl FnOnce(&mut Self) -> T) -> T {
        let names = self.names.clone();
        self.tries += 1;
        let result = work(self);
        self.tries -= 1;
        if self.tries == 0 {
            self.tried.retain(|_, own| own.is_err());
        }
        self.names = names;
        result
    }

    fn own_variable(&mut self, name: &str, term: &Term) -> Result<Term> {
        if self.is_in_callback {
            return stop(format!("changes the variable `{name}`"));
        }
        let code = self.json_option(term, false)?;
        let name = self.name(name);
        self.first
            .push(format!("let {name}: Option<Value> = {code};"));
        self.variables.insert(name.clone());
        self.reassigned.insert(name.clone());
        Ok(Term::place(name, Kind::Owned))
    }

    fn symbol(&self, identifier: &IdentifierReference<'a>) -> Option<SymbolId> {
        let scoping = self.project.files[self.file].semantic.scoping();
        scoping.get_reference(identifier.reference_id()).symbol_id()
    }

    fn identifier(&mut self, identifier: &IdentifierReference<'a>) -> Result<Term> {
        let name = identifier.name.as_str();
        let scoping = self.project.files[self.file].semantic.scoping();
        let Some(symbol) = self.symbol(identifier) else {
            return match name {
                "undefined" => Ok(Term::undefined()),
                "Infinity" => Ok(Term::new(INFINITY, Kind::Number)),
                "NaN" => Ok(Term::new("f64::NAN", Kind::Number)),
                _ => stop(format!("uses `{name}`")),
            };
        };
        if let Some(term) = self.local_value(symbol, name) {
            return term;
        }
        let is_at_top = scoping.symbol_scope_id(symbol) == scoping.root_scope_id();
        if scoping.symbol_is_mutated(symbol) && !is_at_top {
            return stop(format!("uses the variable `{name}`, which changes"));
        }
        let place = self.project.resolve(self.file, symbol);
        let value = self.known(name);
        self.outer_value(name, place, value)
    }

    fn local_value(&mut self, symbol: SymbolId, name: &str) -> Option<Result<Term>> {
        Some(match self.locals.get(&symbol)? {
            Local::Term(term) => {
                let term = term.clone();
                let is_outer = term.kind != Kind::Parts
                    && self
                        .captures
                        .as_ref()
                        .is_some_and(|captures| captures.outer.contains(&symbol));
                match is_outer {
                    true => self.capture(symbol, term),
                    false => Ok(self.at_present(term)),
                }
            }
            Local::Function(_) | Local::OwnFunction(_) => {
                stop(format!("uses the function `{name}`"))
            }
            Local::Outdated(reason) => Err(Stop::Outdated(snake(name), reason.clone())),
            Local::Unavailable(reason) if reason.text == THROWS => Err(Stop::Throws),
            Local::Unavailable(reason) => stop(reason.clone()),
        })
    }

    fn outer_value(&mut self, name: &str, place: Resolved, value: Option<&Value>) -> Result<Term> {
        let unknown = || stop(format!("uses `{name}`"));
        if let Resolved::Local(file, symbol) = place {
            if let Some(term) = self.marks(file, symbol) {
                return Ok(term);
            }
            if (self.project.is_changed(&place) || self.project.is_set_later(file, symbol))
                && let Some(term) = self.state(file, symbol, name)?
            {
                return Ok(term);
            }
            if let Some(term) = self.environment_place(file, symbol) {
                return Ok(term);
            }
            let own = &self.project.files[file];
            if let Some((key, default)) = own.variable_of(symbol) {
                let term = Term::place("env", Kind::Environment);
                let term = self.member(&term, &key)?;
                return match default {
                    Some(default) => self.or_default(term, default),
                    None => Ok(term),
                };
            }
            if let Some(initializer) = own.initializer(symbol) {
                let callee = match initializer.get_inner_expression() {
                    Expression::CallExpression(call) => Some(&call.callee),
                    Expression::NewExpression(new) => Some(&new.callee),
                    _ => None,
                };
                if callee.is_some_and(|callee| {
                    intl::intl_name(callee).is_some() || self.is_stripe(file, callee)
                }) || is_fixed_date(initializer)
                {
                    return self.outside_value(file, initializer);
                }
                if let Some(term) = self.sql_constant(file, name, initializer, value)? {
                    return Ok(term);
                }
                match self.environment_value(file, initializer) {
                    Ok(None) => {}
                    Ok(Some(term)) => return Ok(term),
                    Err(Stop::Reason(_)) => return unknown(),
                    Err(stop) => return Err(stop),
                }
            }
        }
        let Some(value) = value else {
            let literal = match place {
                Resolved::Local(file, symbol) => self.project.files[file].initializer(symbol),
                _ => None,
            };
            return match literal.and_then(json::literal) {
                Some(literal) => Ok(Term::constant(literal)),
                None => unknown(),
            };
        };
        let is_written = self.is_written(&place);
        let is_setting = |value: &Value| !is_written && self.graph.holds_environment(value);
        match self.graph.item(value) {
            Item::Undefined => Ok(Term::undefined()),
            Item::Plain(value) if is_setting(value) => unknown(),
            Item::Plain(Value::Object(number)) => match self.special_number(number) {
                Some(term) => term,
                None => unknown(),
            },
            Item::Plain(value) => Ok(self.plain_term(value)),
            Item::Node(
                _,
                Node {
                    kind: NodeKind::Other { name, text, .. },
                    ..
                },
            ) if name == "RegExp" => texts::pattern_of(text),
            Item::Node(index, _) => {
                let is_fixed = !self.project.is_changed(&place);
                if is_fixed && let Some(term) = self.schema_place(index, &place)? {
                    return Ok(term);
                }
                if let Some((name @ ("Map" | "Set"), items)) = self.graph.collection(value)
                    && is_fixed
                    && !is_setting(&items)
                    && let Some(call) = constant_call(index, &place)
                {
                    let kind = if name == "Map" { Kind::Map } else { Kind::Set };
                    return Ok(Term::place(call, kind));
                }
                let known = self
                    .graph
                    .plain(value, 0)
                    .filter(|known| is_fixed && !is_setting(known));
                Ok(match (known, constant_call(index, &place)) {
                    (Some(known), _) if is_short_list(&known) => Term::constant(known),
                    (Some(known), Some(call)) => Term {
                        known,
                        ..Term::place(call, Kind::Item)
                    },
                    _ if !is_fixed => return unknown(),
                    _ => Term {
                        constant: value.clone(),
                        ..Term::new(name, Kind::Data)
                    },
                })
            }
        }
    }

    pub fn is_written(&self, place: &Resolved) -> bool {
        let Resolved::Local(file, symbol) = *place else {
            return false;
        };
        let initializer = self.project.files[file].initializer(symbol);
        initializer.is_some_and(|own| self.project.is_written(file, own.span()))
    }

    pub fn plain_term(&self, value: &Value) -> Term {
        let path = value
            .as_str()
            .and_then(|text| files::own_path(self.project, text));
        path.unwrap_or_else(|| Term::constant(value.clone()))
    }

    fn environment_value(
        &mut self,
        file: FileId,
        value: &'a Expression<'a>,
    ) -> Result<Option<Term>> {
        let is_function = matches!(
            value.get_inner_expression(),
            Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_)
        );
        match is_function || !self.project.reads_environment(file, value.span()) {
            true => Ok(None),
            false => self.outside_value(file, value).map(Some),
        }
    }

    fn outside_value(&mut self, file: FileId, value: &'a Expression<'a>) -> Result<Term> {
        if self.depth >= calls::MAX_DEPTH {
            return stop("reads the environment");
        }
        let known = match file == self.file {
            true => self.environment,
            false => &[],
        };
        let mut inner = self.outside(file, known);
        let term = match inner.is_boolean(value) {
            true => values::boolean(inner.condition(value)?.into_code()),
            false => inner.value(value)?,
        };
        if !inner.first.is_empty() || waits(&term.code) {
            return stop("reads the environment");
        }
        self.absorb(inner);
        Ok(Term {
            is_place: false,
            ..term
        })
    }

    fn environment_part(&mut self, member: &StaticMemberExpression<'a>) -> Result<Option<Term>> {
        let Expression::Identifier(name) = member.object.get_inner_expression() else {
            return Ok(None);
        };
        let Some(symbol) = self.symbol(name) else {
            return Ok(None);
        };
        let Resolved::Local(file, symbol) = self.project.resolve(self.file, symbol) else {
            return Ok(None);
        };
        let Some(Expression::ObjectExpression(object)) = self.project.files[file]
            .initializer(symbol)
            .map(Expression::get_inner_expression)
        else {
            return Ok(None);
        };
        let mut value = None;
        for property in &object.properties {
            let Some(property) = property.as_property() else {
                return Ok(None);
            };
            if json::key(&property.key).as_deref() == Some(member.property.name.as_str()) {
                value = Some(&property.value);
            }
        }
        match value {
            Some(value) if self.project.uses_sql => {
                let name = format!("{}_{}", name.name, member.property.name);
                match self.sql_constant(file, &name, value, None)? {
                    Some(term) => Ok(Some(term)),
                    None => self.environment_value(file, value),
                }
            }
            Some(value) => self.environment_value(file, value),
            None => Ok(None),
        }
    }

    fn member(&mut self, term: &Term, key: &str) -> Result<Term> {
        if term.kind == Kind::Parts {
            return self.part_of(term, key);
        }
        if self.is_filled(&term.code, key) {
            return stop(format!("reads `{key}` after it changed"));
        }
        let is_late = self.captures.as_ref().is_some_and(|own| own.is_late);
        if term.kind == Kind::Request && key == "transactionID" && is_late {
            let code = format!("open_transaction(&{})", term.code);
            return Ok(Term::new(code, Kind::MaybeTransaction));
        }
        if matches!(term.known, Value::Array(_) | Value::Object(_)) {
            if let (Value::Array(items), "length") = (&term.known, key) {
                return Ok(Term::constant(items.len().into()));
            }
            return Ok(match term.known.get(key) {
                None if term.known.is_array() => {
                    Term::place(format!("{}.prop({})", term.code, quote(key)), Kind::Json)
                }
                None if term.known.as_object().is_some_and(Map::is_empty) => {
                    return stop(format!("reads `{key}` of an empty object"));
                }
                None => Term::undefined(),
                Some(Value::Array(_) | Value::Object(_)) => Term {
                    known: term.known[key].clone(),
                    ..Term::place(format!("{}.prop({})", term.code, quote(key)), Kind::Json)
                },
                Some(value) => Term::constant(value.clone()),
            });
        }
        if let Some(part) = self.operation_part(term, key) {
            return Ok(part);
        }
        if let Some(date) = self.schedule_date(term, key) {
            return Ok(date);
        }
        if key == "constructor"
            && let Some(class) = self.class_of(term)?
        {
            return Ok(class);
        }
        let find = |table: &'static [Member]| match table.iter().find(|(name, ..)| *name == key) {
            Some((_, code, kind)) => Ok(Term {
                is_place: term.is_place && !code.contains('('),
                ..Term::new(format!("{}{code}", term.code), *kind)
            }),
            None => stop(format!("reads `{key}`")),
        };
        match term.kind {
            Kind::Undefined => Ok(Term::undefined()),
            Kind::Class if key == "name" => Ok(Term::new(&*term.code, Kind::Scalar)),
            Kind::Database => find(DATABASE),
            Kind::Tables => self.computed(term, &Term::constant(key.into())),
            Kind::Drizzle | Kind::MaybeDrizzle if key == "db" => Ok(term.clone()),
            Kind::SqlParts if key == "length" => {
                Ok(Term::new(format!("{}.len()", term.code), Kind::Integer))
            }
            Kind::Environment if key == NODE_ENV => Ok(Term::new("node_env()", Kind::Text)),
            Kind::Environment => Ok(Term::new(
                format!("env::var({}).ok()", quote(key)),
                Kind::Scalar,
            )),
            Kind::Answer if term.constant == key => Ok(Term {
                is_place: term.is_place,
                ..Term::new(format!("{}.response", term.code), Kind::MaybeResponse)
            }),
            Kind::Answer => self.member(&answered_value(term), key),
            Kind::Response => match key {
                "headers" => Ok(Term::new(format!("{}.headers()", term.code), Kind::Headers)),
                "ok" => Ok(Term::new(
                    format!("{}.status().is_success()", term.code),
                    Kind::Bool,
                )),
                "status" => Ok(Term::new(
                    format!("{}.status().as_u16()", term.code),
                    Kind::Integer,
                )),
                _ => stop(format!("reads `{key}` of a response")),
            },
            Kind::Collections => self.computed(term, &Term::constant(key.into())),
            Kind::Fields(COLLECTION_IN) if key == "config" => Ok(Term {
                kind: Kind::Fields(COLLECTION_CONFIG),
                ..term.clone()
            }),
            Kind::Fields(CONFIG) if matches!(key, "collections" | "globals") => Ok(Term::new(
                format!("listed_{key}(&{})", term.code),
                Kind::Json,
            )),
            Kind::Fields(CONFIG) if matches!(key, "admin" | "cors" | "csrf" | "custom") => {
                let code = format!("part_of(&{}.{key})", term.code);
                Ok(Term::new(code, Kind::Owned))
            }
            Kind::Fields(COLLECTION_PARTS | GLOBAL_PARTS)
                if matches!(
                    key,
                    "admin" | "custom" | "dbName" | "fields" | "flattenedFields"
                ) =>
            {
                let code = format!("part_of(&{}.{})", term.code, snake(key));
                Ok(Term::new(code, Kind::Owned))
            }
            Kind::Fields(COLLECTION_PARTS) if matches!(key, "defaultSort" | "labels") => {
                let code = format!("part_of(&{}.{})", term.code, snake(key));
                Ok(Term::new(code, Kind::Owned))
            }
            Kind::Dated => self.dated_member(term, key),
            Kind::Fields(PARSED) if key == "data" => {
                Ok(self.with_dates(find(PARSED)?, &term.constant))
            }
            Kind::Fields(table) => find(table),
            Kind::Error | Kind::SchemaError if key == "issues" => {
                Ok(Term::new(format!("{}.issues()", term.code), Kind::Json))
            }
            Kind::Address if !ADDRESS.iter().any(|(own, ..)| *own == key) => {
                let link = self.request_url(term)?;
                self.member(&link, key)
            }
            Kind::Address => find(ADDRESS),
            Kind::Fetched => find(FETCHED),
            Kind::Link => find(LINK),
            Kind::MaybeLink if key == "searchParams" => Ok(Term::new(
                format!("{}{MAYBE_PARAMS}", term.code),
                Kind::Params,
            )),
            Kind::MaybeLink => {
                find(LINK)?;
                Ok(Term::new(
                    format!("{}.as_ref().map(Url::{})", term.code, snake(key)),
                    Kind::Scalar,
                ))
            }
            Kind::Request if matches!(key, "formData" | "json" | "text") => {
                Ok(Term::new(key, Kind::Method))
            }
            Kind::Headers if matches!(key, "entries" | "forEach" | "get" | "has" | "keys") => {
                Ok(Term::new(key, Kind::Method))
            }
            Kind::Request
                if LINK.iter().any(|(own, ..)| *own == key)
                    && !REQUEST.iter().any(|(own, ..)| *own == key) =>
            {
                let address = Term::place(format!("{}.uri", term.code), Kind::Address);
                let link = self.request_url(&address)?;
                self.member(&link, key)
            }
            Kind::Request if key == "method" => match self.request_method(term) {
                Some(method) => Ok(method),
                None => find(REQUEST),
            },
            Kind::Request => find(REQUEST),
            Kind::Cms if key == "secret" => Ok(Term::new(
                format!("payload_secret(&{})", term.code),
                Kind::Text,
            )),
            Kind::Cms => find(CMS),
            Kind::Upload => find(UPLOAD),
            Kind::Error if key == "message" => {
                Ok(Term::place(format!("{}.message", term.code), Kind::Text))
            }
            Kind::Failure | Kind::SchemaError if matches!(key, "message" | "name") => {
                let part = match key {
                    "name" => "&*error.name",
                    _ => "error.message.as_str()",
                };
                Ok(Term::new(
                    format!("{}.as_ref().map(|error| {part})", term.code),
                    Kind::Scalar,
                ))
            }
            Kind::Error if key == "stack" => {
                Ok(Term::new(format!("{}.to_string()", term.code), Kind::Text))
            }
            Kind::Failure | Kind::SchemaError if key == "stack" => {
                Ok(Term::new(format!("{}.error_text()", term.code), Kind::Text))
            }
            Kind::Error if key == "name" => Ok(Term::new(
                format!("{}.name.to_string()", term.code),
                Kind::Text,
            )),
            Kind::Error | Kind::Failure | Kind::SchemaError if ERROR_PARTS.contains(&key) => Ok(
                Term::new(format!("{}.part({})", term.code, quote(key)), Kind::Owned),
            ),
            Kind::Error if key == "status" => Ok(Term::new(
                format!("{}.status.as_u16()", term.code),
                Kind::Integer,
            )),
            Kind::Error if key == "data" => Ok(Term::new(
                format!("{}.data.as_ref()", term.code),
                Kind::Json,
            )),
            Kind::Documents if key == "length" => {
                Ok(Term::new(format!("{}.len()", term.code), Kind::Integer))
            }
            Kind::Object if key == "taskStatus" && term.code == OUTER_JOB => Ok(Term::new(
                "args.tasks.job().prop(\"taskStatus\")",
                Kind::Json,
            )),
            Kind::Entry if matches!(key, "name" | "size" | "type") => Ok(Term::new(
                format!("{}.prop({})", term.code, quote(key)),
                Kind::Json,
            )),
            Kind::Raw if matches!(key, "byteLength" | "length") => {
                Ok(Term::new(format!("{}.len()", term.code), Kind::Integer))
            }
            Kind::MaybeMap | Kind::MaybeSet if key == "size" => Ok(Term::new(
                format!("{}.as_ref().map(|own| own.len())", term.code),
                Kind::Scalar,
            )),
            Kind::Map | Kind::Set if key == "size" => {
                Ok(Term::new(format!("{}.len()", term.code), Kind::Integer))
            }
            Kind::Context => Ok(Term::new(
                format!("{}.get({})", term.code, quote(key)),
                Kind::Owned,
            )),
            Kind::Localization => {
                let part = match key {
                    "defaultLocale" => "&localization.default_locale",
                    _ => return stop(format!("reads `{key}` of the localization")),
                };
                Ok(Term::new(
                    format!("{}.as_ref().map(|localization| {part})", term.code),
                    Kind::Scalar,
                ))
            }
            Kind::I18n if key == "language" => {
                Ok(Term::place(format!("{}.language", term.code), Kind::Scalar))
            }
            Kind::I18n if key == "t" => Ok(Term::place(&*term.code, Kind::Translate)),
            Kind::Json
            | Kind::Owned
            | Kind::Object
            | Kind::Optional
            | Kind::Document
            | Kind::Item
            | Kind::Found
            | Kind::Scalar
            | Kind::Text
                if key == "length" =>
            {
                Ok(Term::new(format!("{}.length()", term.code), Kind::Scalar))
            }
            Kind::Json
            | Kind::Owned
            | Kind::Object
            | Kind::Optional
            | Kind::Document
            | Kind::Item => Ok(Term {
                is_place: term.is_place,
                ..Term::new(format!("{}.prop({})", term.code, quote(key)), Kind::Json)
            }),
            Kind::Constant => Ok(match (&term.constant, term.constant.get(key)) {
                (_, Some(value)) => Term::constant(value.clone()),
                (Value::Array(items), None) if key == "length" => {
                    Term::constant(items.len().into())
                }
                (Value::String(text), None) if key == "length" => {
                    Term::constant(text.encode_utf16().count().into())
                }
                _ => Term::undefined(),
            }),
            Kind::Data if self.project.is_changed_part(key) => {
                stop(format!("reads `{}.{key}`, which changes", term.code))
            }
            Kind::Data => {
                let found = self.graph.member(&term.constant, key).cloned();
                match found {
                    Some(value) => {
                        self.known_part(value, format!("{}.{key}", term.code), &term.constant)
                    }
                    None if self.lacks(&term.constant, key) => Ok(Term::undefined()),
                    None => stop(format!("reads `{key}` of `{}`", term.code)),
                }
            }
            Kind::Choice => self.choice_member(term, key),
            Kind::Unknown(name) => stop(format!("reads `{name}`")),
            Kind::Found => stop(format!("reads `{key}` of a match")),
            _ => stop(format!("reads `{key}`")),
        }
    }

    fn is_captured(&self, name: &str) -> bool {
        self.captures
            .as_ref()
            .is_some_and(|own| own.taken.contains_key(name))
    }

    fn name(&mut self, original: &str) -> String {
        let base = match snake(original) {
            name if name.is_empty() => "value".into(),
            name if is_keyword(&name) => format!("{name}_"),
            name => name,
        };
        let mut name = base.clone();
        let mut number = 2;
        while self.is_captured(&name) || !self.names.insert(name.clone()) {
            name = format!("{base}_{number}");
            number += 1;
        }
        name
    }

    fn snippet(&self, expression: &impl GetSpan) -> String {
        let text = expression
            .span()
            .source_text(self.project.files[self.file].source);
        let line = text.lines().map(str::trim).collect::<Vec<_>>().join(" ");
        let line = line.replace(" .", ".").replace("( ", "(");
        match line.char_indices().nth(40) {
            Some((end, _)) => format!("`{}…`", &line[..end]),
            None => format!("`{line}`"),
        }
    }
}

fn is_empty_object(expression: &Expression<'_>) -> bool {
    json::literal(expression)
        .is_some_and(|value| value.as_object().is_some_and(serde_json::Map::is_empty))
}

fn is_short_list(value: &Value) -> bool {
    value.as_array().is_some_and(|items| {
        let is_simple = |item: &Value| !item.is_array() && !item.is_object();
        items.iter().all(is_simple) && value.to_string().len() <= MAX_LIST_LENGTH
    })
}
