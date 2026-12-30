use std::{collections::HashMap, rc::Rc};

use oxc::{
    ast::{
        AstKind,
        ast::{Argument, BindingPattern, CallExpression, Expression, Statement},
    },
    semantic::SymbolId,
};

use super::{
    Body, Kind, LOOP, Local, Mode, Output, Reason, Result, Source, Stop, Term, Translation,
    Translator, attempts,
    calls::{MAX_DEPTH, single},
    closures::Work,
    definitions::digest,
    is_whole, locks,
    locks::Access,
    lost::UNUSED,
    maybe::{LINK_OUTPUTS, SQL_OUTPUTS},
    members::PARSED,
    mentions, passed, replaced,
    responses::Answers,
    source_of, stop,
    values::{Property, bare},
    waits,
};
use crate::{
    json,
    project::{FileId, Project},
};

const MARK: char = '\u{1}';
const MAX_ATTEMPTS: usize = 4;
const MIN_LINES: usize = 4;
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Given {
    Cms,
    Date,
    Document,
    Drizzle,
    Failure,
    FormerDocument,
    Function(Work),
    Json,
    Link,
    Parsed,
    Request,
    Response,
    Schema,
    Sql,
    User,
}

impl Given {
    fn kind(self) -> Kind {
        match self {
            Self::Cms => Kind::Cms,
            Self::Date => Kind::Date,
            Self::Document => Kind::Document,
            Self::Drizzle => Kind::Drizzle,
            Self::Link => Kind::Link,
            Self::Sql => Kind::Sql,
            Self::Failure => Kind::SchemaError,
            Self::FormerDocument | Self::User => Kind::Optional,
            Self::Function(work) => Kind::Function(work),
            Self::Json => Kind::Json,
            Self::Parsed => Kind::Fields(PARSED),
            Self::Request => Kind::Request,
            Self::Response => Kind::Response,
            Self::Schema => Kind::Schema,
        }
    }

    fn rust(self, life: &str) -> String {
        match self {
            Self::Cms => format!("&{life}Cms"),
            Self::Date => "f64".into(),
            Self::Document => format!("&{life}Document"),
            Self::Drizzle => format!("&{life}Drizzle"),
            Self::Link => format!("&{life}Url"),
            Self::Sql => format!("&{life}Sql"),
            Self::Failure => format!("Option<&{life}Error>"),
            Self::FormerDocument => format!("Option<&{life}Document>"),
            Self::Function(work) => work.rust(!life.is_empty()),
            Self::Json => format!("Option<&{life}Value>"),
            Self::Parsed => format!("&{life}Parsed"),
            Self::Request => format!("&{life}Req"),
            Self::Response => "Response".into(),
            Self::Schema => format!("&{life}Schema"),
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
    pattern: &'a BindingPattern<'a>,
    default: Option<&'a Expression<'a>>,
}

fn slots<'a>(source: &Source<'a>) -> Vec<Slot<'a>> {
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
        match parts {
            Some(parts) => slots.extend(parts.into_iter().map(|(key, pattern)| Slot {
                at,
                key: Some(key),
                pattern,
                default: None,
            })),
            None => slots.push(Slot {
                at,
                key: None,
                pattern: &parameter.pattern,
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
    statements.iter().any(|statement| match statement {
        Statement::ReturnStatement(last) => last.argument.is_some(),
        Statement::BlockStatement(block) => returns_value(&block.body),
        Statement::IfStatement(own) => {
            returns_value(std::slice::from_ref(&own.consequent))
                || own
                    .alternate
                    .as_ref()
                    .is_some_and(|other| returns_value(std::slice::from_ref(other)))
        }
        Statement::ForInStatement(own) => returns_value(std::slice::from_ref(&own.body)),
        Statement::ForOfStatement(own) => returns_value(std::slice::from_ref(&own.body)),
        Statement::ForStatement(own) => returns_value(std::slice::from_ref(&own.body)),
        Statement::WhileStatement(own) => returns_value(std::slice::from_ref(&own.body)),
        Statement::SwitchStatement(own) => {
            own.cases.iter().any(|case| returns_value(&case.consequent))
        }
        Statement::TryStatement(own) => {
            returns_value(&own.block.body)
                || own
                    .handler
                    .as_ref()
                    .is_some_and(|handler| returns_value(&handler.body.body))
        }
        _ => false,
    })
}

impl<'a> Translator<'_, 'a> {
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
                let mut given = call.arguments.iter().filter_map(Argument::as_expression);
                self.calls_itself(file, &source)
                    || self.is_shared(file, &source)
                        && !given.any(|argument| self.is_table(argument))
                        && !self.is_condition(call)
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
                (Some(body), _) => inner.is_boolean(body),
                (None, Body::Statements(statements)) => {
                    matches!(inner.guarded(statements), Ok(Some(_)))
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
            (Err(Stop::Reason(reason)), Some((file, source))) if self.is_shared(file, &source) => {
                Err(Stop::Inlines((file, source.span.start), reason))
            }
            (result, _) => result,
        }
    }

    fn local_function(&self, callee: &Expression<'a>) -> Option<Source<'a>> {
        let Expression::Identifier(name) = callee.get_inner_expression() else {
            return None;
        };
        match self.locals.get(&self.symbol(name)?) {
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

    pub fn call_own(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        if !self.is_own_call(call) {
            return Ok(None);
        }
        self.note_unclear(call);
        let called = self.function_called(&call.callee);
        let mut given = call.arguments.iter().filter_map(Argument::as_expression);
        let has_function = given.any(|own| self.function_at(own).is_some());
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
        self.uses_all(call, &source)?;
        let mut lines = Vec::new();
        let mut objects = HashMap::new();
        let mut given = Vec::new();
        for slot in slots(&source) {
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
                        Some(value) => {
                            match self.given_function(value, (file, &source), slot.pattern)? {
                                Some(function) => function,
                                None => self.value(value)?,
                            }
                        }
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
                (Some(argument), None, _) => {
                    match self.given_function(argument, (file, &source), slot.pattern)? {
                        Some(function) => function,
                        None => self.value(argument)?,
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
        let Some((_, source)) = self.function_called(callee) else {
            return stop(format!("calls {}", self.snippet(callee)));
        };
        if given.len() < source.parameters.items.len().min(3) {
            return stop("calls a list with an unusual function");
        }
        let mut terms = Vec::new();
        for slot in slots(&source) {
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
        let key = (file, source.span.start);
        if let Some(function) = self.functions.get(&key) {
            self.project.definitions.uses(key, function);
        } else {
            let is_shared = self.is_shared(file, &source);
            let kinds = given.iter().map(|term| match self.given_as(term) {
                own @ (Given::Cms
                | Given::Drizzle
                | Given::Link
                | Given::Sql
                | Given::Failure
                | Given::Function(_)
                | Given::Parsed
                | Given::Request
                | Given::Response
                | Given::Schema) => own,
                own if is_shared => own,
                _ => Given::Json,
            });
            match is_shared {
                true => self.define_shared(callee, key, &source, kinds.collect())?,
                false => self.define(callee, key, &source, kinds.collect())?,
            }
        }
        let function = self.functions[&key].clone();
        let mut arguments = Vec::new();
        for (at, (term, kind)) in given.iter().zip(&function.kinds).enumerate() {
            if function.skipped.contains(&at) {
                match self.acts(term) {
                    true => return stop(UNUSED),
                    false => continue,
                }
            }
            arguments.push(match *kind {
                Given::Json => self.lent_option(term)?,
                kind if self.given_as(term) == kind => self.lent_out(term),
                _ => return stop("calls a function with different values"),
            });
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
        let mark = if is_inside && !is_in_circle {
            format!("{MARK}")
        } else {
            String::new()
        };
        let code = format!("{}({mark}{})", function.name, all.join(", "));
        let kind = match function.output {
            Output::Answer => Kind::Answer,
            Output::Condition => Kind::Bool,
            Output::Date => Kind::Date,
            Output::Drizzle => Kind::Drizzle,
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
            _ => term,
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

    fn given_as(&self, term: &Term) -> Given {
        if let Some(given) = self.given.get(&term.code) {
            return *given;
        }
        let ends = |end: &str| term.code.ends_with(end);
        match term.kind {
            Kind::Cms if term.is_place => Given::Cms,
            Kind::Date => Given::Date,
            Kind::Drizzle => Given::Drizzle,
            Kind::Link => Given::Link,
            Kind::Sql => Given::Sql,
            Kind::Document if term.is_place => Given::Document,
            Kind::Function(work) => Given::Function(work),
            Kind::Optional if ends("req.user") => Given::User,
            Kind::Optional if ends(".original_doc") || ends(".previous_doc") => {
                Given::FormerDocument
            }
            Kind::Request if term.is_place => Given::Request,
            Kind::Response => Given::Response,
            Kind::Error | Kind::SchemaError => Given::Failure,
            Kind::Fields(PARSED) if !self.holds_date(term) => Given::Parsed,
            Kind::Schema if !self.holds_date(term) => Given::Schema,
            _ => Given::Json,
        }
    }

    fn lent_out(&self, term: &Term) -> String {
        let code = bare(&term.code);
        match self.given_as(term) {
            Given::Function(_) if term.is_place => format!("&{code}"),
            Given::Function(_) => term.code.clone(),
            _ if self.given.contains_key(code) => code.into(),
            Given::Failure if term.kind == Kind::Error => format!("Some(&{code})"),
            Given::Failure => format!("{code}.as_ref()"),
            Given::Date | Given::Response | Given::Schema => code.into(),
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
                throws: function.throws,
                inlined: self.mode.inlined.clone(),
                is_inline: self.mode.is_inline,
                ..Mode::default()
            };
            match self.defined(callee, key, source, &function, mode) {
                Ok(defined) => {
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
        for output in self.shared_outputs(key.0, source) {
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

    pub fn own_outputs(&self, file: FileId, source: &Source<'a>) -> Vec<Output> {
        let text = source.span.source_text(self.project.files[file].source);
        let mut outputs = Vec::new();
        if text.contains("URL") {
            outputs.extend(LINK_OUTPUTS);
        }
        if self.project.uses_sql {
            outputs.extend(SQL_OUTPUTS);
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
                vec![Output::Date, Output::FieldValue]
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
        inner.answers = Answers::default();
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
        let mut parameters = Vec::new();
        for (slot, kind) in slots(source).iter().zip(&function.kinds) {
            let name = inner.name(match (slot.pattern.get_binding_identifier(), &slot.key) {
                _ if *kind == Given::Cms => "cms",
                (Some(name), _) => name.name.as_str(),
                (None, Some(key)) => key,
                (None, None) => "source",
            });
            if !matches!(kind, Given::Date | Given::Json) {
                inner.lent.insert(name.clone());
                inner.given.insert(name.clone(), *kind);
            }
            if *kind == Given::Request {
                inner.request = Some(name.clone());
            }
            let mut term = Term::place(&*name, kind.kind());
            if let Some(default) = slot.default {
                inner.names.remove(&name);
                term = inner.with_default(term, default, slot.pattern)?;
            }
            let mut first = std::mem::take(&mut inner.first);
            let term = inner.declare(slot.pattern, Ok(term), &mut first);
            inner.first = first;
            inner.bind(slot.pattern, term);
            parameters.push(name);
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
        if function.is_shared
            && (inner.changes
                || parameters
                    .iter()
                    .zip(&function.kinds)
                    .any(|(name, kind)| *kind != Given::Response && inner.changed.contains(name))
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
        let is_waiting = waits(&code);
        let states = match is_waiting {
            true => Vec::new(),
            false => inner.shared_in(&code, true),
        };
        code = match is_waiting {
            true => inner.with_locks(code)?,
            false => locks::given(&code, &states)?,
        };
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
                Some(Kind::Cms) => "Cms",
                Some(Kind::Document) => "Document",
                Some(Kind::Json) => "Option<Value>",
                Some(Kind::Owned) => "Option<Value>",
                Some(Kind::Request) => "Req",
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
            let is_lent = !matches!(kind, Given::Date | Given::Json);
            if function.is_shared && is_lent && !mentions(&code, name) && !calls_itself {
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
            if !matches!(kind, Given::Function(_) | Given::Json) {
                shared.push(name);
            }
        }
        let given: String = outer.iter().map(|own| format!("{}, ", own.name)).collect();
        let mut code = code.replace(MARK, &given);
        for name in shared {
            code = passed(&code, name);
        }
        for own in outer.iter().filter(|own| own.is_changed && !own.is_state) {
            let lines =
                code.split('\n')
                    .map(|line| match line.starts_with(&format!("{} = ", own.name)) {
                        true => format!("*{line}"),
                        false => line.into(),
                    });
            code = lines.collect::<Vec<_>>().join("\n");
        }
        let output = function.output.rust();
        let output = match function.throws || is_waiting {
            true => format!("Result<{output}>"),
            false => output.into(),
        };
        let types = types.join(", ");
        let lives = if types.contains("'f") { "<'f>" } else { "" };
        let (signature, body) = match (is_boxed, output.as_str()) {
            (true, _) => (
                format!("<'f>({types}) -> BoxFuture<'f, {output}>"),
                format!("Box::pin(async move {{\n{code}\n}})"),
            ),
            (false, "()") => (format!("{lives}({types})"), code),
            (false, _) => (format!("{lives}({types}) -> {output}"), code),
        };
        let code = format!("fn {}{signature} {{\n{body}\n}}", function.name);
        self.functions.extend(
            inner
                .functions
                .into_iter()
                .filter(|(own, inner)| *own != key && !inner.code.is_empty()),
        );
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
