use std::{
    collections::{BTreeMap, HashMap, HashSet},
    rc::Rc,
};

use oxc::{
    ast::{
        AstKind,
        ast::{
            Argument, BindingIdentifier, BindingPattern, CallExpression, Expression,
            ObjectPropertyKind, ReturnStatement, Statement,
        },
    },
    semantic::SymbolId,
    span::Span,
};

use super::{
    Body, Captures, Kind, LOOP, Local, Mode, Nothing, OWN, Output, Reason, Result, Source, Stop,
    TAKEN, Target, Term, Translation, Translator, attempts,
    calls::{MAX_DEPTH, single},
    closures::{Uses, Work},
    dates::is_date,
    definitions::digest,
    is_whole, locks,
    locks::Access,
    lost::UNUSED,
    maybe::{LINK_OUTPUTS, SQL_OUTPUTS, optional},
    members::PARSED,
    mentions, passed, places, replaced,
    responses::Answers,
    several::{type_of_all, with_parts},
    source_of,
    states::SHARED,
    stop,
    values::{Property, bare},
    waits,
    waits::WAITS_IN_CALLBACK,
};
use crate::{
    json,
    module::JS_FUNCTIONS,
    project::{FileId, Project},
    rust::snake,
};

pub const MARK: char = '\u{1}';
pub const CIRCLE: char = '\u{6}';
const MAX_ATTEMPTS: usize = 4;
const MIN_LINES: usize = 4;
const VERSIONS: u32 = 4;
pub const HELPER: &str = "helper_of_the_app_";

#[derive(Clone, PartialEq)]
pub struct Function {
    pub name: String,
    pub is_shared: bool,
    called: String,
    code: String,
    signature: String,
    body: String,
    kinds: Vec<Given>,
    skipped: Vec<usize>,
    outer: Vec<Outer>,
    output: Output,
    answers: Answers,
    throws: bool,
    waits: bool,
}

impl Function {
    pub fn body(&self) -> &str {
        &self.body
    }

    pub fn constant(name: &str, called: &str, body: &str, output: &str) -> Self {
        Self {
            name: name.into(),
            is_shared: true,
            called: called.into(),
            code: format!("fn {name}() -> {output} {{\n{body}\n}}"),
            signature: format!("() -> {output}"),
            body: body.into(),
            kinds: Vec::new(),
            skipped: Vec::new(),
            outer: Vec::new(),
            output: Output::FieldValue,
            answers: Answers::default(),
            throws: false,
            waits: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Given {
    BigInt,
    Changed,
    ChangedDocument,
    Cms,
    Date,
    Document,
    Drizzle,
    Failure,
    Fetched,
    FormerDocument,
    Function(Work),
    Json,
    Link,
    Map(bool),
    MaybeDate(Nothing),
    Missing,
    Parsed,
    Promise,
    Raw,
    Request,
    Response,
    Schema,
    Set(bool),
    Sql,
    Transaction,
    User,
}

impl Given {
    fn kind(self) -> Kind {
        match self {
            Self::BigInt => Kind::BigInt,
            Self::Changed => Kind::Owned,
            Self::ChangedDocument => Kind::Document,
            Self::Cms => Kind::Cms,
            Self::Date => Kind::Date,
            Self::Document => Kind::Document,
            Self::Drizzle => Kind::Drizzle,
            Self::Fetched => Kind::Fetched,
            Self::Link => Kind::Link,
            Self::Map(_) => Kind::Map,
            Self::MaybeDate(nothing) => Kind::MaybeDate(nothing),
            Self::Raw => Kind::Raw,
            Self::Set(_) => Kind::Set,
            Self::Sql => Kind::Sql,
            Self::Failure => Kind::SchemaError,
            Self::FormerDocument | Self::User => Kind::Optional,
            Self::Function(work) => Kind::Function(work),
            Self::Json => Kind::Json,
            Self::Missing => Kind::Undefined,
            Self::Parsed => Kind::Fields(PARSED),
            Self::Promise => Kind::Promise,
            Self::Request => Kind::Request,
            Self::Response => Kind::Response,
            Self::Schema => Kind::Schema,
            Self::Transaction => Kind::MaybeTransaction,
        }
    }

    fn changed(self) -> Self {
        match self {
            Self::Document => Self::ChangedDocument,
            Self::Json => Self::Changed,
            own => own,
        }
    }

    fn unchanged(self) -> Self {
        match self {
            Self::ChangedDocument => Self::Document,
            Self::Changed => Self::Json,
            own => own,
        }
    }

    fn rust(self, life: &str) -> String {
        match self {
            Self::Cms => format!("&{life}Cms"),
            Self::BigInt => "i128".into(),
            Self::Changed => format!("&{life}mut Option<Value>"),
            Self::ChangedDocument => format!("&{life}mut Document"),
            Self::Date => "f64".into(),
            Self::Map(true) => format!("&{life}mut Map"),
            Self::Map(false) => format!("&{life}Map"),
            Self::MaybeDate(_) => "Option<f64>".into(),
            Self::Raw => format!("&{life}Bytes"),
            Self::Set(true) => format!("&{life}mut Set"),
            Self::Set(false) => format!("&{life}Set"),
            Self::Document => format!("&{life}Document"),
            Self::Drizzle => format!("&{life}Drizzle"),
            Self::Fetched => format!("&{life}Fetched"),
            Self::Link => format!("&{life}Url"),
            Self::Sql => format!("&{life}Sql"),
            Self::Failure => format!("Option<&{life}Error>"),
            Self::FormerDocument => format!("Option<&{life}Document>"),
            Self::Function(work) => work.rust(!life.is_empty()),
            Self::Json | Self::Missing => format!("Option<&{life}Value>"),
            Self::Parsed => format!("&{life}Parsed"),
            Self::Promise => "impl Future<Output = Result<Option<Value>>> + Send + 'static".into(),
            Self::Request => format!("&{life}Req"),
            Self::Response => "Response".into(),
            Self::Schema => format!("&{life}Schema"),
            Self::Transaction => "Option<TransactionId>".into(),
            Self::User => format!("Option<&{life}User>"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Helper {
    pub file: FileId,
    pub at: u32,
    pub token: String,
    pub name: String,
    pub signature: String,
    pub body: String,
    pub is_async: bool,
}

#[derive(Clone, PartialEq)]
struct Outer {
    name: String,
    code: String,
    is_changed: bool,
    is_copied: bool,
    is_state: bool,
}

pub type Key = (FileId, u32);

struct Slot<'a> {
    at: usize,
    key: Option<String>,
    owner: Option<&'a BindingIdentifier<'a>>,
    pattern: Option<&'a BindingPattern<'a>>,
    default: Option<&'a Expression<'a>>,
}

fn slots<'a>(project: &Project<'a>, file: FileId, source: &Source<'a>) -> Vec<Slot<'a>> {
    let mut slots = Vec::new();
    for (at, parameter) in source.parameters.items.iter().enumerate() {
        let parts = match &parameter.pattern {
            BindingPattern::ObjectPattern(object) if object.rest.is_none() => object
                .properties
                .iter()
                .map(|property| Some((json::key(&property.key)?, &property.value)))
                .collect::<Option<Vec<_>>>(),
            _ => None,
        };
        if let Some(keys) = project.parts_of(file, parameter) {
            slots.extend(keys.into_iter().map(|key| Slot {
                at,
                key: Some(key),
                owner: parameter.pattern.get_binding_identifier(),
                pattern: None,
                default: None,
            }));
            continue;
        }
        match parts {
            Some(parts) => slots.extend(parts.into_iter().map(|(key, pattern)| Slot {
                at,
                key: Some(key),
                owner: None,
                pattern: Some(pattern),
                default: None,
            })),
            None => slots.push(Slot {
                at,
                key: None,
                owner: None,
                pattern: Some(&parameter.pattern),
                default: parameter.initializer.as_deref(),
            }),
        }
    }
    slots
}

pub fn function_of<'a>(
    project: &Project<'a>,
    file: FileId,
    symbol: SymbolId,
) -> Option<Source<'a>> {
    let semantic = &project.files[file].semantic;
    match semantic.symbol_declaration(symbol).kind() {
        AstKind::VariableDeclarator(declarator) => {
            match declarator.init.as_ref()?.get_inner_expression() {
                Expression::ArrowFunctionExpression(arrow) => {
                    source_of(semantic.nodes().kind(arrow.node_id()))
                }
                Expression::FunctionExpression(function) => {
                    source_of(semantic.nodes().kind(function.node_id()))
                }
                _ => None,
            }
        }
        kind => source_of(kind),
    }
}

pub fn returns_value(statements: &[Statement<'_>]) -> bool {
    returns(statements, |last| last.argument.is_some())
}

pub fn returns(statements: &[Statement<'_>], is_right: fn(&ReturnStatement<'_>) -> bool) -> bool {
    let one = |own| returns(std::slice::from_ref(own), is_right);
    statements.iter().any(|statement| match statement {
        Statement::ReturnStatement(last) => is_right(last),
        Statement::BlockStatement(block) => returns(&block.body, is_right),
        Statement::IfStatement(own) => {
            one(&own.consequent) || own.alternate.as_ref().is_some_and(one)
        }
        Statement::ForInStatement(own) => one(&own.body),
        Statement::ForOfStatement(own) => one(&own.body),
        Statement::ForStatement(own) => one(&own.body),
        Statement::WhileStatement(own) => one(&own.body),
        Statement::SwitchStatement(own) => own
            .cases
            .iter()
            .any(|case| returns(&case.consequent, is_right)),
        Statement::TryStatement(own) => {
            returns(&own.block.body, is_right)
                || own
                    .handler
                    .as_ref()
                    .is_some_and(|handler| returns(&handler.body.body, is_right))
        }
        _ => false,
    })
}

impl<'a> Translator<'_, 'a> {
    fn uses_of_slot(&self, file: FileId, slot: &Slot<'a>, function: Span) -> Uses {
        let semantic = &self.project.files[file].semantic;
        let nodes = match (slot.owner, &slot.key, slot.pattern) {
            (Some(owner), Some(key), _) => self.project.part_uses(file, owner.symbol_id(), key),
            (_, _, Some(BindingPattern::BindingIdentifier(name))) => {
                let references = semantic.symbol_references(name.symbol_id());
                references.map(|reference| reference.node_id()).collect()
            }
            _ => return Uses::unknown(),
        };
        self.uses_of(file, nodes, function)
    }

    fn changes_slot(&self, slot: &Slot<'a>) -> bool {
        let scoping = self.project.files[self.file].semantic.scoping();
        let name = slot
            .pattern
            .and_then(BindingPattern::get_binding_identifier);
        slot.default.is_none()
            && name.is_some_and(|name| {
                let symbol = name.symbol_id();
                !scoping.symbol_is_mutated(symbol) && self.is_changed(symbol)
            })
    }

    fn takes_parts(&self, file: FileId, source: &Source<'a>) -> bool {
        let mut parameters = source.parameters.items.iter();
        parameters.any(|own| self.project.parts_of(file, own).is_some())
    }

    pub fn calls_itself(&self, file: FileId, source: &Source<'a>) -> bool {
        let semantic = &self.project.files[file].semantic;
        let mut symbols = semantic.scoping().symbol_ids();
        let own = symbols.find(|symbol| {
            function_of(self.project, file, *symbol)
                .is_some_and(|own| own.span.start == source.span.start)
        });
        own.is_some_and(|own| {
            semantic.symbol_references(own).any(|reference| {
                let at = semantic.reference_span(reference).start;
                (source.span.start..source.span.end).contains(&at)
            })
        })
    }

    fn is_shared(&self, file: FileId, source: &Source<'a>) -> bool {
        if self.mode.is_inline
            || self.mode.inlined.contains_key(&(file, source.span.start))
            || source.parameters.rest.is_some()
            || {
                let mut own = source.parameters.items.iter();
                own.any(|own| self.project.takes_options(file, own, None))
            }
        {
            return false;
        }
        let text = source.span.source_text(self.project.files[file].source);
        self.place_names(file, source).is_some()
            && (!text.contains("this") || self.has_one_owner(file, source))
            && (self.depth >= MAX_DEPTH
                || single(source.body).is_none()
                || text.lines().count() >= MIN_LINES
                || self.repeats_parameter(file, source)
                || self.takes_function(file, source)
                || self.takes_parts(file, source)
                || self.calls_itself(file, source))
    }

    pub fn is_own_function(&mut self, callee: &Expression<'a>) -> bool {
        if self.given_term(callee).is_some() {
            return true;
        }
        match self.function_called(callee) {
            Some((file, source)) => {
                self.calls_itself(file, &source) || self.is_shared(file, &source)
            }
            None => false,
        }
    }

    pub fn is_own_call(&mut self, call: &CallExpression<'a>) -> bool {
        match self.function_called(&call.callee) {
            Some((file, source)) => {
                let mut given = call.arguments.iter().zip(&source.parameters.items);
                let mut is_table = || {
                    given.any(|(argument, parameter)| {
                        let argument = argument.as_expression();
                        let is_split = matches!(&parameter.pattern,
                            BindingPattern::ObjectPattern(own) if own.rest.is_none());
                        argument.is_some_and(|own| {
                            let is_literal = matches!(
                                own.get_inner_expression(),
                                Expression::ObjectExpression(_)
                            );
                            !(is_split && is_literal) && self.is_table(own)
                        }) && self.project.parts_of(file, parameter).is_none()
                    })
                };
                self.calls_itself(file, &source)
                    || self.is_shared(file, &source) && !is_table() && !self.is_condition(call)
            }
            None => false,
        }
    }

    pub fn is_shared_call(&mut self, call: &CallExpression<'a>) -> bool {
        match self.function_called(&call.callee) {
            Some((file, source)) => {
                self.is_shared(file, &source) && !self.calls_itself(file, &source)
            }
            None => false,
        }
    }

    fn is_condition(&mut self, call: &CallExpression<'a>) -> bool {
        self.try_out(|own| {
            let Ok((mut inner, source)) = own.helper(call) else {
                return false;
            };
            let place = inner.place(source.span, "condition");
            if let Some(Ok(known)) = own.recalled(place) {
                return known;
            }
            let is_condition = |_: &mut Self| match (single(source.body), source.body) {
                (Some(body), _) => inner.gives_boolean(body, true),
                (None, Body::Statements(statements)) => {
                    matches!(inner.guarded(statements, true), Ok(Some(_)))
                }
                _ => false,
            };
            own.remembered(place, is_condition, |known| Some(Ok(*known)))
        })
    }

    fn unless_shared<T>(
        &self,
        called: Option<(FileId, Source<'a>)>,
        result: Result<T>,
    ) -> Result<T> {
        match (result, called) {
            (Err(Stop::Reason(reason)), Some((file, source)))
                if reason.text != WAITS_IN_CALLBACK && self.is_shared(file, &source) =>
            {
                Err(Stop::Inlines((file, source.span.start), reason))
            }
            (result, _) => result,
        }
    }

    fn local_function(&self, callee: &Expression<'a>) -> Option<Source<'a>> {
        match self.local_of(callee) {
            Some(Local::Function(source) | Local::OwnFunction(source)) => Some(*source),
            _ => None,
        }
    }

    pub fn function_called(&mut self, callee: &Expression<'a>) -> Option<(FileId, Source<'a>)> {
        if let Some(source) = self.local_function(callee) {
            return Some((self.file, source));
        }
        let called = self.site_called(callee)?;
        Some((called.file, called.source))
    }

    fn gives_function(&self, argument: &Expression<'a>) -> bool {
        if let Expression::ObjectExpression(object) = argument.get_inner_expression() {
            return object.properties.iter().any(|property| match property {
                ObjectPropertyKind::ObjectProperty(own) => self.function_at(&own.value).is_some(),
                _ => false,
            });
        }
        self.function_at(argument).is_some()
    }

    pub fn call_own(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        if !self.is_own_call(call) {
            return Ok(None);
        }
        self.note_unclear(call);
        let called = self.function_called(&call.callee);
        let mut given = call.arguments.iter().filter_map(Argument::as_expression);
        let has_function = given.any(|own| self.gives_function(own));
        let result = self.call_given(call);
        match has_function {
            true => result,
            false => self.unless_shared(called, result),
        }
    }

    fn call_given(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        let mut arguments = Vec::new();
        for argument in &call.arguments {
            match argument.as_expression() {
                Some(argument) => arguments.push(argument),
                None => return stop("spreads a list"),
            }
        }
        let Some((file, source)) = self.function_called(&call.callee) else {
            return Ok(None);
        };
        self.uses_all(call, (file, &source))?;
        let mut lines = Vec::new();
        let mut objects = HashMap::new();
        let mut given = Vec::new();
        for slot in slots(self.project, file, &source) {
            let uses = self.uses_of_slot(file, &slot, source.span);
            let argument = arguments.get(slot.at).copied();
            let object = match argument.map(Expression::get_inner_expression) {
                Some(Expression::ObjectExpression(object)) => self.properties(object).ok(),
                _ => None,
            };
            let is_spread = |property: &Property| matches!(property, Property::Spread(_));
            given.push(match (argument, &slot.key, object) {
                (None, ..) => Term::undefined(),
                (Some(_), Some(key), Some(object)) if !object.iter().any(is_spread) => {
                    let value = object.iter().rev().find_map(|property| match property {
                        Property::Value(own, value) if own == key => Some(*value),
                        _ => None,
                    });
                    match value {
                        Some(value) => match self.given_function(value, (file, &source), uses)? {
                            Some(function) => function,
                            None => self.value(value)?,
                        },
                        None => Term::undefined(),
                    }
                }
                (Some(argument), Some(key), _) => {
                    let object = match objects.get(&slot.at).cloned() {
                        Some(object) => object,
                        None => {
                            let mut term = self.value(argument)?;
                            if self.acts(&term) {
                                term = self.declare_as("source", term, &mut lines);
                            }
                            objects.insert(slot.at, term.clone());
                            term
                        }
                    };
                    self.member(&object, key)?
                }
                (Some(argument), None, _)
                    if let Some(pattern) = slot.pattern
                        && let Some(promise) = self.given_promise(argument, file, pattern)? =>
                {
                    promise
                }
                (Some(argument), None, _) => {
                    match self.given_function(argument, (file, &source), uses)? {
                        Some(function) => function,
                        None => self.value_for((file, slot.pattern), argument)?,
                    }
                }
            });
        }
        let term = self.call_slots(&call.callee, &given)?;
        if lines.is_empty() {
            return Ok(Some(term));
        }
        let code = format!("{{\n{}\n{}\n}}", lines.join("\n"), term.code);
        Ok(Some(Term { code, ..term }))
    }

    pub fn call_with(&mut self, callee: &Expression<'a>, given: &[Term]) -> Result<Term> {
        if let Some(function) = self.given_term(callee) {
            return self.call_given_function(function, given);
        }
        let called = self.function_called(callee);
        let result = self.call_with_terms(callee, given);
        self.unless_shared(called, result)
    }

    fn call_with_terms(&mut self, callee: &Expression<'a>, given: &[Term]) -> Result<Term> {
        let Some((file, source)) = self.function_called(callee) else {
            return stop(format!("calls {}", self.snippet(callee)));
        };
        if given.len() < source.parameters.items.len().min(3) {
            return stop("calls a list with an unusual function");
        }
        let mut terms = Vec::new();
        for slot in slots(self.project, file, &source) {
            let term = given.get(slot.at).cloned();
            terms.push(match (term, &slot.key) {
                (Some(term), Some(key)) => self.member(&term, key)?,
                (Some(term), None) => term,
                (None, _) => Term::undefined(),
            });
        }
        self.call_slots(callee, &terms)
    }

    fn call_slots(&mut self, callee: &Expression<'a>, given: &[Term]) -> Result<Term> {
        let Some((file, source)) = self.function_called(callee) else {
            return stop(format!("calls {}", self.snippet(callee)));
        };
        let views: Vec<_> = given.iter().map(|own| self.error_view(own)).collect();
        let has_views = given
            .iter()
            .zip(&views)
            .any(|(own, view)| own.code != view.code);
        if has_views && self.calls_itself(file, &source) {
            return self.call_filled(callee, (file, source), &views);
        }
        match self.call_filled(callee, (file, source), given) {
            Err(_) if has_views => self.call_filled(callee, (file, source), &views),
            result => result,
        }
    }

    fn call_filled(
        &mut self,
        callee: &Expression<'a>,
        (file, source): (FileId, Source<'a>),
        given: &[Term],
    ) -> Result<Term> {
        self.same_request(given)?;
        let has_work = given
            .iter()
            .any(|own| matches!(own.kind, Kind::Function(_)));
        let is_lent = has_work && self.project.comes_back(file, source.span);
        let given: Vec<_> = given.iter().map(|own| lent_work(own, is_lent)).collect();
        let given = given.as_slice();
        let start = source.span.start;
        let mut versions = (start..start + VERSIONS).map(|at| (file, at));
        let key = versions.find(|key| match self.functions.get(key) {
            Some(own) => own.code.is_empty() || self.fits(given, own),
            None => true,
        });
        let Some(key) = key else {
            return stop("calls a function with different values");
        };
        if let Some(function) = self.functions.get(&key) {
            self.project.definitions.uses(key, function);
        } else {
            let is_shared = self.is_shared(file, &source);
            let calls_itself = self.calls_itself(file, &source);
            let slots = slots(self.project, file, &source);
            let kinds = given
                .iter()
                .enumerate()
                .map(|(at, term)| match self.given_as(term) {
                    own if let Some(slot) = slots.get(at)
                        && let Some(date) = self.project.date_given(
                            file,
                            &source.parameters.items[slot.at],
                            slot.key.as_deref(),
                        )
                        && (is_date(term) || own == Given::Json && optional(term).is_some()) =>
                    {
                        match date {
                            Kind::MaybeDate(nothing) => Given::MaybeDate(nothing),
                            _ => Given::Date,
                        }
                    }
                    own @ (Given::BigInt
                    | Given::Cms
                    | Given::Drizzle
                    | Given::Fetched
                    | Given::Link
                    | Given::Map(_)
                    | Given::Raw
                    | Given::Set(_)
                    | Given::Sql
                    | Given::Failure
                    | Given::Function(_)
                    | Given::Parsed
                    | Given::Promise
                    | Given::Request
                    | Given::Response
                    | Given::Schema
                    | Given::Transaction) => own,
                    Given::Json
                        if term.is_nothing()
                            && slots.get(at).is_some_and(|slot| {
                                let own = &source.parameters.items[slot.at];
                                self.project.takes_request(file, own, slot.key.as_deref())
                            }) =>
                    {
                        Given::Missing
                    }
                    Given::ChangedDocument => Given::Document,
                    own @ (Given::Changed | Given::Document) if calls_itself => own.unchanged(),
                    own if is_shared => own.unchanged(),
                    _ => Given::Json,
                });
            match is_shared {
                true => self.define_shared(callee, key, &source, kinds.collect())?,
                false => self.define(callee, key, &source, kinds.collect())?,
            }
        }
        let function = self.functions[&key].clone();
        let mut arguments = Vec::new();
        let mut changed = Vec::new();
        for (at, (term, kind)) in given.iter().zip(&function.kinds).enumerate() {
            if *kind == Given::Missing && !term.is_nothing() {
                return stop("calls a function with different values");
            }
            if function.skipped.contains(&at) {
                match self.acts(term) {
                    true => return stop(UNUSED),
                    false => continue,
                }
            }
            arguments.push(match *kind {
                Given::Json => self.lent_option(term)?,
                Given::Date if is_date(term) => self.number(term)?,
                Given::MaybeDate(_) if let Some(code) = optional(term) => code,
                Given::Map(true) | Given::Set(true) if term.kind == kind.kind() => {
                    self.lent_to_change(term)
                }
                Given::Changed | Given::ChangedDocument => {
                    let code = self.lent_with_changes(term, *kind)?;
                    changed.push((arguments.len(), term.code.clone()));
                    code
                }
                Given::Document if self.given_as(term) == Given::ChangedDocument => {
                    term.code.clone()
                }
                kind if self.given_as(term) == kind => self.lent_out(term),
                _ => return stop("calls a function with different values"),
            });
        }
        for (at, name) in changed {
            let mut others = arguments.iter().enumerate();
            if others.any(|(other, code)| other != at && mentions(code, &name)) {
                return stop("gives a function a value and a part of it to change");
            }
        }
        let is_inside = function.code.is_empty();
        let is_in_circle = is_inside && function.is_shared && !self.names.contains(&function.name);
        if is_in_circle && function.output == Output::Answer {
            return stop(LOOP);
        }
        let is_around = |outer: &Outer| !outer.is_state;
        if !is_inside && self.captures.is_some() && function.outer.iter().any(is_around) {
            return stop("calls a function of the function around it");
        }
        let mut all = Vec::new();
        for outer in function.outer.iter().filter(|_| !is_inside) {
            if outer.is_changed {
                self.change(&outer.code)?;
            }
            all.push(match (outer.is_changed, outer.is_copied) {
                (true, _) => format!("&mut {}", outer.code),
                (false, true) => outer.code.clone(),
                (false, false) => format!("&{}", outer.code),
            });
        }
        all.extend(arguments);
        let mark = match is_inside && !is_in_circle {
            true => format!("{MARK}"),
            false if is_in_circle || self.leads_back(&function, &mut HashSet::new()) => {
                format!("{CIRCLE}")
            }
            false => String::new(),
        };
        let code = format!("{}({mark}{})", function.name, all.join(", "));
        let kind = match function.output {
            Output::Answer => Kind::Answer,
            Output::BigInt => Kind::BigInt,
            Output::Error => Kind::Error,
            Output::Condition => Kind::Bool,
            Output::Date => Kind::Date,
            Output::Map => Kind::Map,
            Output::MaybeDate(nothing) => Kind::MaybeDate(nothing),
            Output::Raw => Kind::Raw,
            Output::Set => Kind::Set,
            Output::Several => Kind::Several,
            Output::Drizzle => Kind::Drizzle,
            Output::Fetched => Kind::Fetched,
            Output::Link => Kind::Link,
            Output::MaybeDrizzle => Kind::MaybeDrizzle,
            Output::MaybeLink => Kind::MaybeLink,
            Output::MaybeResponse => Kind::MaybeResponse,
            Output::MaybeSql => Kind::MaybeSql,
            Output::Sql => Kind::Sql,
            Output::Response => Kind::Response,
            Output::String => Kind::Text,
            Output::Unit => Kind::Undefined,
            _ => Kind::Owned,
        };
        let term = if function.waits {
            self.wait(&code, kind)?
        } else if function.throws {
            self.must_throw()?;
            Term::new(format!("{code}?"), kind)
        } else {
            Term::new(code, kind)
        };
        for (term, given) in given.iter().zip(&function.kinds) {
            if *given == Given::Response && term.is_place {
                self.lose(&term.code);
            }
        }
        Ok(match &function.answers.key {
            Some(key) if kind == Kind::Answer => Term {
                constant: key.as_str().into(),
                ..term
            },
            _ if kind == Kind::Several => with_parts(term, &function.answers.parts),
            _ => term,
        })
    }

    fn fits(&self, given: &[Term], function: &Function) -> bool {
        given
            .iter()
            .zip(&function.kinds)
            .all(|(term, kind)| match kind {
                Given::Json => true,
                Given::Date => is_date(term),
                Given::MaybeDate(_) => optional(term).is_some(),
                Given::ChangedDocument | Given::Map(true) | Given::Set(true) => {
                    term.kind == kind.kind()
                }
                Given::Changed => term.kind != Kind::Document,
                Given::Document if self.given_as(term) == Given::ChangedDocument => true,
                Given::Missing => term.is_nothing(),
                kind => self.given_as(term) == *kind,
            })
    }

    fn lose(&mut self, code: &str) {
        for local in self.locals.values_mut() {
            if matches!(local, Local::Term(term) if term.code == code) {
                *local = Local::Unavailable("uses a response after a function got it".into());
            }
        }
    }

    pub fn lent_option(&mut self, term: &Term) -> Result<String> {
        Ok(match term.kind {
            Kind::Dated => return stop("passes dates of zod to a function"),
            Kind::Json => term.code.clone(),
            Kind::Undefined => "None".into(),
            Kind::Item if term.is_place => format!("Some(&{})", term.code),
            Kind::Owned => format!("{}.as_ref()", term.code),
            _ => {
                let code = self.json_option(term, false)?;
                let inner = code
                    .strip_prefix("Some(")
                    .and_then(|code| code.strip_suffix(')'));
                match inner.filter(|inner| is_whole(inner)) {
                    Some(inner) => format!("Some(&{inner})"),
                    None => format!("{code}.as_ref()"),
                }
            }
        })
    }

    pub fn is_given(&self, name: &str) -> bool {
        let is_own = |own: &Captures| own.later.is_some() && own.taken.contains_key(name);
        self.given.contains_key(name) && !self.captures.as_ref().is_some_and(is_own)
    }

    fn given_as(&self, term: &Term) -> Given {
        if let Kind::Function(work) = term.kind {
            return Given::Function(work);
        }
        if let Some(given) = self.given.get(&term.code) {
            return *given;
        }
        let ends = |end: &str| term.code.ends_with(end);
        match term.kind {
            Kind::Cms if term.is_place => Given::Cms,
            Kind::BigInt => Given::BigInt,
            Kind::Date => Given::Date,
            Kind::Map => Given::Map(false),
            Kind::MaybeDate(nothing) => Given::MaybeDate(nothing),
            Kind::Raw => Given::Raw,
            Kind::Set => Given::Set(false),
            Kind::Drizzle => Given::Drizzle,
            Kind::Fetched => Given::Fetched,
            Kind::Link => Given::Link,
            Kind::Sql => Given::Sql,
            Kind::Document if term.is_place => Given::Document,
            Kind::Optional if ends("req.user") => Given::User,
            Kind::Optional if ends(".original_doc") || ends(".previous_doc") => {
                Given::FormerDocument
            }
            Kind::Request if term.is_place => Given::Request,
            Kind::Response => Given::Response,
            Kind::Error | Kind::SchemaError => Given::Failure,
            Kind::Fields(PARSED) if !self.holds_date(term) => Given::Parsed,
            Kind::Schema if !self.holds_date(term) => Given::Schema,
            Kind::MaybeTransaction | Kind::Transaction => Given::Transaction,
            Kind::Promise => Given::Promise,
            _ => Given::Json,
        }
    }

    fn leads_back(&self, function: &Function, seen: &mut HashSet<Key>) -> bool {
        function.body.split(HELPER).skip(1).any(|rest| {
            let key = rest.split('(').next().and_then(|own| own.split_once('_'));
            let key = key.and_then(|(file, at)| Some((file.parse().ok()?, at.parse().ok()?)));
            key.is_some_and(|key| {
                let is_new = seen.insert(key);
                let called = self.functions.get(&key).filter(|_| is_new);
                called.is_some_and(|own| own.code.is_empty() || self.leads_back(own, seen))
            })
        })
    }

    fn lent_to_change(&mut self, term: &Term) -> String {
        let is_given = self.given.contains_key(&term.code);
        if term.is_place {
            self.changed.insert(term.code.clone());
        }
        match is_given {
            true => term.code.clone(),
            false => format!("&mut {}", bare(&term.code)),
        }
    }

    fn lent_with_changes(&mut self, term: &Term, kind: Given) -> Result<String> {
        if !term.is_place {
            let code = match kind {
                Given::ChangedDocument => self.document(term)?,
                _ => self.variable_code(term, true)?,
            };
            return Ok(format!("&mut {}", bare(&code)));
        }
        let is_given = self.given.get(&term.code) == Some(&kind);
        let is_own = term.kind == kind.kind()
            && (kind == Given::ChangedDocument || self.variables.contains(&term.code));
        if !is_given && !is_own {
            return stop(format!(
                "changes `{}` in a function that calls itself",
                term.code
            ));
        }
        self.changed_target(&Target::Variable(term.code.clone()))?;
        Ok(match is_given {
            true => term.code.clone(),
            false => format!("&mut {}", term.code),
        })
    }

    fn lent_out(&self, term: &Term) -> String {
        let code = bare(&term.code);
        match self.given_as(term) {
            Given::Function(work) if term.is_place && !work.is_lent => format!("&{code}"),
            Given::Function(_) => term.code.clone(),
            Given::Transaction => optional(term).unwrap_or_default(),
            _ if self.is_given(code) => code.into(),
            Given::Failure if term.kind == Kind::Error => format!("Some(&{code})"),
            Given::Failure => format!("{code}.as_ref()"),
            Given::BigInt | Given::Date | Given::Promise | Given::Response | Given::Schema => {
                code.into()
            }
            Given::FormerDocument => format!("{code}.as_deref()"),
            Given::User => format!("{code}.as_ref()"),
            _ => format!("&{code}"),
        }
    }

    fn define(
        &mut self,
        callee: &Expression<'a>,
        key: Key,
        source: &Source<'a>,
        kinds: Vec<Given>,
    ) -> Result<()> {
        let Some(called) = self.name_of(callee) else {
            return stop("calls an unnamed function");
        };
        let mut function = Function {
            name: self.name(&called),
            is_shared: false,
            called: called.clone(),
            code: String::new(),
            signature: String::new(),
            body: String::new(),
            kinds,
            skipped: Vec::new(),
            outer: Vec::new(),
            output: source.gives(),
            answers: Answers::default(),
            throws: false,
            waits: false,
        };
        let names = self.names.clone();
        for _ in 0..MAX_ATTEMPTS {
            self.functions.insert(key, function.clone().into());
            self.names = names.clone();
            let mode = Mode {
                copied: self.mode.copied.clone(),
                throws: function.throws,
                inlined: self.mode.inlined.clone(),
                is_inline: self.mode.is_inline,
                ..Mode::default()
            };
            match self.defined(callee, key, source, &function, mode) {
                Ok(defined) => {
                    if defined.kinds != function.kinds {
                        function.kinds = defined.kinds;
                        continue;
                    }
                    if defined.waits == function.waits {
                        self.functions.insert(key, defined.into());
                        return Ok(());
                    }
                    function.waits = defined.waits;
                    function.throws = defined.waits;
                }
                Err(Stop::Throws) if !function.throws => function.throws = true,
                Err(Stop::Reason(_))
                    if function.output != Output::Unit && matches!(source.body, Body::Value(_)) =>
                {
                    function.output = Output::Unit;
                }
                Err(error) => {
                    self.functions.remove(&key);
                    return Err(match error {
                        Stop::Reason(reason) => {
                            Stop::Reason(reason.through(format!("calls `{called}`")))
                        }
                        error => error,
                    });
                }
            }
        }
        self.functions.remove(&key);
        stop(format!("calls `{called}`"))
    }

    fn define_shared(
        &mut self,
        callee: &Expression<'a>,
        key: Key,
        source: &Source<'a>,
        kinds: Vec<Given>,
    ) -> Result<()> {
        let place = digest((key, self.root, &kinds));
        let definitions = &self.project.definitions;
        if let Some(known) = definitions.known(place, &mut self.functions) {
            return known.map(|_| ());
        }
        let before = self.functions.clone();
        let start = definitions.start();
        let result = self.define_new(callee, key, source, &kinds);
        let result = result.map_err(Stop::Reason);
        let functions = (&before, &self.functions);
        let known = Some(result.clone().map(|()| true));
        definitions.finish(start, place, Some(key), functions, known);
        result
    }

    fn define_new(
        &mut self,
        callee: &Expression<'a>,
        key: Key,
        source: &Source<'a>,
        kinds: &[Given],
    ) -> std::result::Result<(), Reason> {
        let Some(called) = self.name_of(callee) else {
            return Err("calls an unnamed function".into());
        };
        let function = |output| Function {
            name: format!("{HELPER}{}_{}", key.0, key.1),
            is_shared: true,
            called: called.clone(),
            code: String::new(),
            signature: String::new(),
            body: String::new(),
            kinds: kinds.to_vec(),
            skipped: Vec::new(),
            outer: Vec::new(),
            output,
            answers: Answers::default(),
            throws: false,
            waits: false,
        };
        let mentions_response = self.mentions_response(key.0, source);
        let mut reason = None;
        if mentions_response {
            match self.define_answer(callee, key, source, &function) {
                Ok(true) => return Ok(()),
                Ok(false) => {}
                Err(own) => reason = Some(own),
            }
        }
        let mut last = Reason::from("calls a function");
        let mut outputs = self.shared_outputs(key.0, source);
        if self.makes_set(key.0, source) {
            outputs.insert(0, Output::Set);
        }
        for output in outputs {
            match self.define_as(callee, key, source, function(output)) {
                Ok(defined) => {
                    self.functions.insert(key, defined.into());
                    return Ok(());
                }
                Err(reason) => last = reason,
            }
        }
        if !mentions_response && let Ok(true) = self.define_answer(callee, key, source, &function) {
            return Ok(());
        }
        for output in self.own_outputs(key.0, source) {
            if let Ok(defined) = self.define_as(callee, key, source, function(output)) {
                self.functions.insert(key, defined.into());
                return Ok(());
            }
        }
        Err(reason.unwrap_or(last))
    }

    fn define_answer(
        &mut self,
        callee: &Expression<'a>,
        key: Key,
        source: &Source<'a>,
        function: &impl Fn(Output) -> Function,
    ) -> std::result::Result<bool, Reason> {
        let before = self.functions.clone();
        let answer = self.define_as(callee, key, source, function(Output::Answer))?;
        let after = std::mem::replace(&mut self.functions, before);
        let found = &answer.answers;
        if found.key.is_none() && !found.is_whole {
            return Ok(false);
        }
        if found.key.is_some() && found.is_whole {
            return Err("returns responses in two ways".into());
        }
        let mut defined = Err(Reason::from(""));
        if !found.has_values {
            defined = self
                .define_as(callee, key, source, function(Output::Response))
                .or_else(|_| self.define_as(callee, key, source, function(Output::MaybeResponse)));
        }
        let defined = defined.unwrap_or_else(|_| {
            self.functions = after;
            answer
        });
        self.functions.insert(key, defined.into());
        Ok(true)
    }

    fn define_as(
        &mut self,
        callee: &Expression<'a>,
        key: Key,
        source: &Source<'a>,
        mut function: Function,
    ) -> std::result::Result<Function, Reason> {
        let mut done = None;
        let names = self.names.clone();
        let before = self.functions.clone();
        let result = attempts((true, true), false, |mode| {
            function.throws = mode.throws;
            loop {
                self.names.clone_from(&names);
                self.functions.clone_from(&before);
                self.functions.insert(key, function.clone().into());
                let defined = self.defined(callee, key, source, &function, mode.clone())?;
                if defined.kinds != function.kinds {
                    function.kinds = defined.kinds;
                    continue;
                }
                if defined.answers.parts != function.answers.parts {
                    function.answers = defined.answers;
                    continue;
                }
                if defined.waits && !function.waits {
                    function.waits = true;
                    function.throws = true;
                    if !mode.throws {
                        return Err(Stop::Throws);
                    }
                    continue;
                }
                let translation = Translation {
                    parameter: String::new(),
                    output: String::new(),
                    body: defined.body.clone(),
                    is_expression: false,
                    waits: defined.waits,
                    helpers: Vec::new(),
                    states: Vec::new(),
                };
                done = Some(defined);
                return Ok(translation);
            }
        });
        self.functions.remove(&key);
        if result.is_err() {
            self.functions = before;
        }
        result?;
        done.ok_or_else(|| "calls a function".into())
    }

    pub fn mentions_response(&self, file: FileId, source: &Source<'a>) -> bool {
        let text = source.span.source_text(self.project.files[file].source);
        text.contains("Response")
    }

    pub fn makes_set(&self, file: FileId, source: &Source<'a>) -> bool {
        let text = source.span.source_text(self.project.files[file].source);
        text.contains("new Set")
    }

    pub fn own_outputs(&self, file: FileId, source: &Source<'a>) -> Vec<Output> {
        let text = source.span.source_text(self.project.files[file].source);
        let mut outputs = Vec::new();
        if text.contains("URL") {
            outputs.extend(LINK_OUTPUTS);
        }
        if text.contains("BigInt") {
            outputs.push(Output::BigInt);
        }
        if text.contains("fetch") || text.contains("Fetch") {
            outputs.push(Output::Fetched);
        }
        if text.contains("Error") || text.contains("new ") {
            outputs.push(Output::Error);
        }
        if text.contains("Map") {
            outputs.push(Output::Map);
        }
        if text.contains("Set") {
            outputs.push(Output::Set);
        }
        if ["Buffer", "Bytes", "create", "digest"]
            .iter()
            .any(|own| text.contains(own))
        {
            outputs.push(Output::Raw);
        }
        if self.project.uses_sql {
            outputs.extend(SQL_OUTPUTS);
        }
        if self.project.uses_sql || text.contains("Map") {
            outputs.push(Output::Several);
        }
        outputs
    }

    pub fn shared_outputs(&self, file: FileId, source: &Source<'a>) -> Vec<Output> {
        if source.gives() == Output::Unit {
            return vec![Output::Unit];
        }
        let text = self.project.files[file].source;
        let returns = source
            .returns
            .map(|returns| returns.source_text(text).trim());
        let returns = returns.map(|returns| {
            let inner = returns
                .strip_prefix("Promise<")
                .and_then(|returns| returns.strip_suffix('>'));
            inner.unwrap_or(returns)
        });
        match returns {
            Some("boolean") => vec![Output::Condition],
            Some("string") => vec![Output::String, Output::FieldValue],
            Some("void") => vec![Output::Unit, Output::FieldValue],
            _ if source.span.source_text(text).contains("Date") => {
                let text = source.span.source_text(text);
                let mut outputs = vec![Output::Date];
                if text.contains("null") {
                    outputs.push(Output::MaybeDate(Nothing::Null));
                }
                if text.contains("undefined") {
                    outputs.push(Output::MaybeDate(Nothing::Undefined));
                }
                outputs.push(Output::FieldValue);
                outputs
            }
            _ if matches!(source.body, Body::Value(_)) => vec![Output::FieldValue, Output::Unit],
            _ => vec![Output::FieldValue],
        }
    }

    pub fn helpers(&self, body: &str) -> Vec<Helper> {
        let shared: Vec<_> = self
            .functions
            .iter()
            .filter(|(_, function)| function.is_shared)
            .collect();
        let mut found: Vec<Helper> = Vec::new();
        let mut texts = vec![body.to_string()];
        while let Some(text) = texts.pop() {
            for (key, function) in &shared {
                if !mentions(&text, &function.name)
                    || found.iter().any(|helper| helper.token == function.name)
                {
                    continue;
                }
                texts.push(function.body.clone());
                found.push(Helper {
                    file: key.0,
                    at: key.1,
                    token: function.name.clone(),
                    name: function.called.clone(),
                    signature: function.signature.clone(),
                    body: function.body.clone(),
                    is_async: function.waits && !function.body.starts_with("Box::pin("),
                });
            }
        }
        found
    }

    fn defined(
        &mut self,
        callee: &Expression<'a>,
        key: Key,
        source: &Source<'a>,
        function: &Function,
        mode: Mode,
    ) -> Result<Function> {
        let mut inner = match self.local_function(callee) {
            Some(_) => self.separate(mode),
            None => {
                let depth = self.depth;
                if function.is_shared {
                    self.depth = 0;
                }
                let helper = self.helper_at(callee);
                self.depth = depth;
                let (mut inner, _) = helper?;
                inner.mode = mode;
                inner
            }
        };
        inner.is_in_callback = false;
        inner.request = None;
        inner.is_entry = false;
        inner.lent.clear();
        inner.given.clear();
        inner.functions = self.functions.clone();
        inner.answers = Answers {
            parts: function.answers.parts.clone(),
            ..Answers::default()
        };
        let reserved = inner.mode.reserved.iter().cloned();
        inner.names = reserved.chain([function.name.clone()]).collect();
        if function.is_shared {
            inner.names.insert(inner.root.into());
            inner.functions.retain(|_, function| function.is_shared);
            inner.filled.clear();
            inner.copies.clear();
            inner.origins.clear();
            inner.changes = false;
            inner.is_in_loop = false;
            inner.owns_file = false;
            inner.tries = 0;
        }
        if let Some(captures) = &mut inner.captures {
            captures.can_change = true;
        }
        let slots = slots(self.project, key.0, source);
        if self.calls_itself(key.0, source) {
            let kinds = slots.iter().zip(&function.kinds);
            let kinds = kinds.map(|(slot, kind)| match inner.changes_slot(slot) {
                true => kind.changed(),
                false if !function.is_shared && *kind == Given::Document => Given::Json,
                false => *kind,
            });
            let kinds: Vec<Given> = kinds.collect();
            if kinds != function.kinds {
                return Ok(Function {
                    kinds,
                    ..function.clone()
                });
            }
        }
        let mut parameters = Vec::new();
        let mut parts: BTreeMap<SymbolId, Vec<(String, Local)>> = BTreeMap::new();
        for (slot, kind) in slots.iter().zip(&function.kinds) {
            let binding = slot
                .pattern
                .and_then(BindingPattern::get_binding_identifier);
            let name = match (binding, &slot.key) {
                _ if *kind == Given::Cms => "cms",
                (Some(name), _) => name.name.as_str(),
                (None, Some(key)) => key,
                (None, None) => "source",
            };
            let is_hidden =
                matches!(kind, Given::Function(_)) && JS_FUNCTIONS.contains(&&*snake(name));
            let name = match is_hidden {
                true => inner.name(&format!("given_{name}")),
                false => inner.name(name),
            };
            let is_own = *kind == Given::Request && self.project.has_steps(key.0, source.span);
            if !is_own
                && !matches!(
                    kind,
                    Given::BigInt
                        | Given::Date
                        | Given::Json
                        | Given::MaybeDate(_)
                        | Given::Missing
                        | Given::Promise
                        | Given::Transaction
                )
            {
                inner.lent.insert(name.clone());
                inner.given.insert(name.clone(), *kind);
            }
            if *kind == Given::Request {
                inner.request = Some(name.clone());
            }
            if *kind == Given::Changed {
                inner.variables.insert(name.clone());
            }
            let mut term = match kind {
                Given::Missing => Term::undefined(),
                Given::Promise => Term::new(format!("{name}.await?"), Kind::Owned),
                kind => Term::place(&*name, kind.kind()),
            };
            if let (Some(owner), Some(key)) = (slot.owner, &slot.key) {
                let own = parts.entry(owner.symbol_id()).or_default();
                own.push((key.clone(), Local::Term(term)));
            } else if let Some(pattern) = slot.pattern {
                if let Some(default) = slot.default {
                    inner.names.remove(&name);
                    term = inner.with_default(term, default, pattern)?;
                }
                let mut term = Ok(term);
                if !matches!(
                    kind,
                    Given::Changed | Given::ChangedDocument | Given::Missing | Given::Promise
                ) {
                    let mut first = std::mem::take(&mut inner.first);
                    term = inner.declare(pattern, term, &mut first);
                    inner.first = first;
                }
                inner.bind(pattern, term);
            }
            parameters.push(name);
        }
        for (symbol, terms) in parts {
            inner.bind_parts(symbol, terms);
        }
        let code = match (function.output, source.body) {
            (Output::Unit, Body::Value(value)) => {
                let code = inner.quiet_steps(Body::Value(value))?;
                match inner.mode.throws {
                    true => format!("{code}\nOk(())"),
                    false => code,
                }
            }
            (output, body) => inner.body(body, output)?,
        };
        if !function.is_shared && inner.changes {
            return stop("changes a value of the function around it");
        }
        let kinds = parameters.iter().zip(&function.kinds);
        let kinds = kinds.map(|(name, kind)| match kind {
            Given::Map(false) if inner.changed.contains(name) => Given::Map(true),
            Given::Set(false) if inner.changed.contains(name) => Given::Set(true),
            kind => *kind,
        });
        let kinds: Vec<Given> = kinds.collect();
        if kinds != function.kinds {
            return Ok(Function {
                kinds,
                ..function.clone()
            });
        }
        if function.is_shared
            && (inner.changes
                || parameters
                    .iter()
                    .zip(&function.kinds)
                    .any(|(name, kind)| match kind {
                        Given::Request if inner.changed.contains(name) => {
                            !self.project.leaves_request(key.0, source.span)
                        }
                        Given::Changed
                        | Given::ChangedDocument
                        | Given::Map(true)
                        | Given::Response
                        | Given::Set(true) => false,
                        _ => inner.changed.contains(name),
                    })
                || mentions(&code, inner.root))
        {
            return stop("changes its parameters");
        }
        let mut code = inner.with_changes(inner.with_first(code));
        let reserved = format!("{}_2", inner.root);
        if function.is_shared && parameters.contains(&reserved) {
            code = replaced(&code, &reserved, inner.root);
            for name in parameters.iter_mut().filter(|name| **name == reserved) {
                *name = inner.root.into();
            }
            if inner.changed.remove(&reserved) {
                inner.changed.insert(inner.root.into());
            }
        }
        let own: HashSet<String> = parameters
            .iter()
            .zip(&function.kinds)
            .filter(|(name, kind)| **kind == Given::Request && inner.changed.contains(*name))
            .map(|(name, _)| name.clone())
            .collect();
        for name in &own {
            code = format!("let mut {name} = {name}.clone();\n{code}");
        }
        let is_waiting = waits(&code);
        let states = match is_waiting {
            true => Vec::new(),
            false => inner.shared_in(&code, true),
        };
        code = match is_waiting {
            true => inner.with_locks(code)?,
            false => locks::given(&code, &states)?,
        };
        if !is_waiting && inner.has_locks(&code) {
            return stop(SHARED);
        }
        let calls_it = |own: &Rc<Function>| own.is_shared && mentions(&own.body, &function.name);
        let is_in_circle = function.is_shared && inner.functions.values().any(calls_it);
        let calls_itself = is_in_circle || code.contains(MARK);
        let is_boxed = is_waiting && (!function.is_shared || calls_itself);
        let mut outer = Vec::new();
        let mut types = Vec::new();
        let taken = inner
            .captures
            .map(|captures| captures.taken)
            .unwrap_or_default();
        let life = if is_boxed { "'f " } else { "" };
        for (name, capture) in taken.iter().filter(|(name, _)| mentions(&code, name)) {
            let own_type = match capture.kind {
                Some(Kind::BigInt) => "i128",
                Some(Kind::Cms) => "Cms",
                Some(Kind::Document) => "Document",
                Some(Kind::Json) => "Option<Value>",
                Some(Kind::Owned) => "Option<Value>",
                Some(Kind::Request) => "Req",
                Some(Kind::Transaction) => "TransactionId",
                Some(Kind::MaybeTransaction) => "Option<TransactionId>",
                _ => return stop(format!("uses `{name}` of the function around it")),
            };
            let is_changed = inner.changed.contains(name);
            let is_copied = capture.kind == Some(Kind::Json);
            types.push(match (is_changed, is_copied) {
                (true, true) => return stop(format!("changes `{name}` of the function around it")),
                (true, false) => format!("{name}: &{life}mut {own_type}"),
                (false, true) => format!("{name}: Option<&{life}Value>"),
                (false, false) => format!("{name}: &{life}{own_type}"),
            });
            outer.push(Outer {
                name: name.clone(),
                code: capture.code.clone(),
                is_changed,
                is_copied,
                is_state: false,
            });
        }
        for lock in self.locks_in(&code) {
            types.push(format!("{lock}: &{life}Common<{}>", self.kind_of(&lock)));
            outer.push(Outer {
                name: lock.clone(),
                code: lock,
                is_changed: false,
                is_copied: false,
                is_state: true,
            });
        }
        for state in states.iter().filter(|own| mentions(&code, &own.name)) {
            let is_changed = state.access == Access::Write;
            let own_type = inner.states.borrow()[&state.token].kind;
            types.push(match is_changed {
                true => format!("{}: &mut {own_type}", state.name),
                false => format!("{}: &{own_type}", state.name),
            });
            outer.push(Outer {
                name: state.name.clone(),
                code: state.token.clone(),
                is_changed,
                is_copied: false,
                is_state: true,
            });
        }
        if is_in_circle && !outer.is_empty() {
            return stop(LOOP);
        }
        let mut shared: Vec<&str> = outer
            .iter()
            .filter(|own| !own.is_changed && !own.is_state)
            .map(|own| own.name.as_str())
            .collect();
        let mut skipped = Vec::new();
        for (at, (name, kind)) in parameters.iter().zip(&function.kinds).enumerate() {
            let is_lent = !matches!(
                kind,
                Given::BigInt
                    | Given::Date
                    | Given::Json
                    | Given::MaybeDate(_)
                    | Given::Transaction
            );
            if *kind == Given::Missing
                || function.is_shared && is_lent && !mentions(&code, name) && !calls_itself
            {
                skipped.push(at);
                continue;
            }
            let place = match mentions(&code, name) {
                true => name.clone(),
                false => format!("_{name}"),
            };
            let changes = match *kind == Given::Response && inner.changed.contains(name) {
                true => "mut ",
                false => "",
            };
            types.push(format!("{changes}{place}: {}", kind.rust(life)));
            if !own.contains(name)
                && !matches!(
                    kind,
                    Given::BigInt
                        | Given::Changed
                        | Given::ChangedDocument
                        | Given::Function(_)
                        | Given::Json
                        | Given::Transaction
                )
            {
                shared.push(name);
            }
        }
        let given: String = outer.iter().map(|own| format!("{}, ", own.name)).collect();
        let mut code = code.replace(MARK, &given);
        for name in shared {
            code = passed(&code, name);
        }
        for (name, kind) in parameters.iter().zip(&function.kinds) {
            if matches!(kind, Given::Changed | Given::ChangedDocument) {
                let ends = |own: &usize| {
                    code[..*own].ends_with('&') && !code[own + name.len()..].starts_with('.')
                };
                let all: Vec<usize> = places(&code, name).filter(ends).collect();
                for at in all.into_iter().rev() {
                    code.insert(at, '*');
                }
            }
        }
        let mut code = without_taken(code.replace([CIRCLE, OWN], ""));
        for own in outer.iter().filter(|own| own.is_changed && !own.is_state) {
            let lines =
                code.split('\n')
                    .map(|line| match line.starts_with(&format!("{} = ", own.name)) {
                        true => format!("*{line}"),
                        false => line.into(),
                    });
            code = lines.collect::<Vec<_>>().join("\n");
        }
        let nested = inner.functions.values().filter(|own| {
            let is_own = !own.is_shared && !own.code.is_empty();
            function.is_shared && is_own
        });
        let nested: String = nested.map(|own| format!("{}\n", own.code)).collect();
        let code = nested + &code;
        let output = match function.output {
            Output::Several => type_of_all(&inner.answers.parts),
            output => output.rust().into(),
        };
        let output = match function.throws || is_waiting {
            true => format!("Result<{output}>"),
            false => output,
        };
        let types = types.join(", ");
        let lives = match (is_boxed || types.contains("'f"), types.contains("'w")) {
            (_, true) => "<'f, 'w: 'f>",
            (true, false) => "<'f>",
            (false, false) => "",
        };
        let (signature, body) = match (is_boxed, output.as_str()) {
            (true, _) => (
                format!("{lives}({types}) -> BoxFuture<'f, {output}>"),
                format!("Box::pin(async move {{\n{code}\n}})"),
            ),
            (false, "()") => (format!("{lives}({types})"), code),
            (false, _) => (format!("{lives}({types}) -> {output}"), code),
        };
        let code = format!("fn {}{signature} {{\n{body}\n}}", function.name);
        self.functions
            .extend(inner.functions.into_iter().filter(|(own, inner)| {
                let is_nested = function.is_shared && !inner.is_shared;
                *own != key && !inner.code.is_empty() && !is_nested
            }));
        Ok(Function {
            code,
            signature,
            body,
            skipped,
            outer,
            answers: inner.answers,
            waits: is_waiting,
            throws: function.throws || is_waiting,
            ..function.clone()
        })
    }

    pub fn with_functions(&self, code: String) -> String {
        let code = without_taken(code);
        let functions: Vec<&str> = self
            .functions
            .values()
            .filter(|function| !function.is_shared)
            .map(|function| function.code.as_str())
            .collect();
        match functions.is_empty() {
            true => code,
            false => format!("{}\n{code}", functions.join("\n")),
        }
    }

    pub fn returns_new(&self, call: &CallExpression<'a>) -> bool {
        let Some(source) = self.function_at(&call.callee).or_else(|| {
            let Expression::Identifier(name) = &call.callee else {
                return None;
            };
            function_of(self.project, self.file, self.symbol(name)?)
        }) else {
            return false;
        };
        match source.body {
            Body::Value(value) => self.is_new(value),
            Body::Statements(statements) => returns_value(statements) && self.all_new(statements),
        }
    }

    fn all_new(&self, statements: &'a [Statement<'a>]) -> bool {
        statements.iter().all(|statement| match statement {
            Statement::ReturnStatement(last) => match &last.argument {
                Some(Expression::Identifier(name)) => {
                    let semantic = &self.project.files[self.file].semantic;
                    self.symbol(name).is_some_and(|symbol| {
                        !semantic.scoping().symbol_is_mutated(symbol)
                            && matches!(semantic.symbol_declaration(symbol).kind(),
                                AstKind::VariableDeclarator(own)
                                    if own.id.get_binding_identifier().is_some()
                                        && own.init.as_ref().is_some_and(|init| self.is_new(init)))
                    })
                }
                Some(value) => self.is_new(value),
                None => true,
            },
            Statement::BlockStatement(block) => self.all_new(&block.body),
            Statement::IfStatement(own) => {
                self.all_new(std::slice::from_ref(&own.consequent))
                    && own
                        .alternate
                        .as_ref()
                        .is_none_or(|other| self.all_new(std::slice::from_ref(other)))
            }
            Statement::ExpressionStatement(_)
            | Statement::FunctionDeclaration(_)
            | Statement::ThrowStatement(_)
            | Statement::VariableDeclaration(_) => true,
            other => !returns_value(std::slice::from_ref(other)),
        })
    }
}

fn lent_work(given: &Term, is_lent: bool) -> Term {
    match given.kind {
        Kind::Function(work) if work.is_lent != is_lent => Term {
            code: match is_lent {
                true => format!("&{}", given.code),
                false => given.code.clone(),
            },
            kind: Kind::Function(work.lent(is_lent)),
            is_place: false,
            ..given.clone()
        },
        _ => given.clone(),
    }
}

fn without_taken(mut code: String) -> String {
    while let Some(at) = code.find(TAKEN) {
        code.remove(at);
        let end = code[at..].find(';').map_or(code.len(), |end| at + end);
        let outer = &code[..code[..at].rfind('\n').unwrap_or_default()];
        let places = [":", " =", ";"].map(|next| format!("let mut {}{next}", &code[at..end]));
        if let Some(start) = places.iter().filter_map(|own| outer.rfind(own)).max() {
            code.replace_range(start..start + "let mut ".len(), "let ");
        }
    }
    code
}
