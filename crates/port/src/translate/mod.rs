mod calls;
mod conditions;
mod members;
mod outputs;
mod statements;
#[cfg(test)]
mod tests;
mod values;

use std::collections::{HashMap, HashSet};

use oxc::{
    ast::{
        AstKind,
        ast::{
            ArrowFunctionBody, BindingPattern, CallExpression, ChainElement,
            ComputedMemberExpression, Expression, FormalParameters, IdentifierReference, Statement,
            StaticMemberExpression,
        },
    },
    semantic::SymbolId,
    span::GetSpan,
};
use serde_json::Value;

use crate::{
    closure::{self, Environment},
    graph::{Graph, Item, Node, NodeKind},
    json,
    project::{FileId, Project, Resolved, SiteId},
    rust::{is_keyword, quote, snake},
    shapes::Signature,
};
use members::{Kind, Member, Parameters, REQUEST, parameters};
use outputs::Output;

const MAX_CLOSURE_LENGTH: usize = 200;

type Result<T> = std::result::Result<T, Stop>;

#[derive(Debug)]
pub enum Stop {
    Reason(String),
    Throws,
}

pub struct Translation {
    pub parameter: String,
    pub output: String,
    pub body: String,
    pub is_expression: bool,
}

impl Translation {
    pub fn closure(&self, args: &str) -> Option<String> {
        if !self.is_expression || self.body.len() >= MAX_CLOSURE_LENGTH {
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
    is_place: bool,
}

impl Term {
    fn new(code: impl Into<String>, kind: Kind) -> Self {
        Self {
            code: code.into(),
            kind,
            constant: Value::Null,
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

enum Local {
    Term(Term),
    Unavailable(String),
}

struct Translator<'t, 'a> {
    project: &'t Project<'a>,
    graph: &'t Graph,
    file: FileId,
    environment: &'t [(String, Value)],
    locals: HashMap<SymbolId, Local>,
    names: HashSet<String>,
    throws: bool,
    changes: bool,
    depth: usize,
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

fn stop<T>(reason: impl Into<String>) -> Result<T> {
    Err(Stop::Reason(reason.into()))
}

struct Source<'a> {
    parameters: &'a FormalParameters<'a>,
    body: Body<'a>,
}

#[derive(Clone, Copy)]
enum Body<'a> {
    Value(&'a Expression<'a>),
    Statements(&'a [Statement<'a>]),
}

fn source<'a>(project: &Project<'a>, site: SiteId) -> Option<Source<'a>> {
    match project.kind(site) {
        AstKind::ArrowFunctionExpression(arrow) => Some(Source {
            parameters: &arrow.params,
            body: match &arrow.body {
                ArrowFunctionBody::FunctionBody(body) => Body::Statements(&body.statements),
                body => Body::Value(body.as_expression()?),
            },
        }),
        AstKind::Function(function) if !function.generator => Some(Source {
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
) -> std::result::Result<Translation, String> {
    let reason = |stop: Stop| match stop {
        Stop::Reason(reason) => reason,
        Stop::Throws => "throws an error".into(),
    };
    let (Some(site), NodeKind::Function { environment, .. }) = (node.site, &node.kind) else {
        return Err("comes from a package".into());
    };
    let Some(source) = source(project, site) else {
        return Err("is a generator".into());
    };
    let Some(parameters) = parameters(signature.args, signature.output, is_positional) else {
        return Err(format!("takes `{}`", signature.args));
    };
    let mut last = format!("returns `{}`", signature.output);
    for output in Output::candidates(signature) {
        for throws in [false, true] {
            if throws && signature.is_sync {
                continue;
            }
            let mut translator = Translator {
                project,
                graph,
                file: project.sites[site].file,
                environment,
                locals: HashMap::new(),
                names: HashSet::from([parameters.name.to_string()]),
                throws,
                changes: false,
                depth: 0,
            };
            match translator.function(&source, &parameters, *output) {
                Ok((body, is_expression)) => {
                    let is_used = mentions(&body, parameters.name);
                    return Ok(Translation {
                        parameter: match (is_used, translator.changes) {
                            (false, _) => "_".into(),
                            (true, false) => parameters.name.into(),
                            (true, true) => format!("mut {}", parameters.name),
                        },
                        output: match throws {
                            true => format!("Result<{}>", output.rust()),
                            false => output.rust().into(),
                        },
                        body,
                        is_expression,
                    });
                }
                Err(Stop::Throws) if !throws => {}
                Err(stop) => {
                    last = reason(stop);
                    break;
                }
            }
        }
    }
    Err(last)
}

fn inside(code: &str) -> Option<&str> {
    code.strip_prefix("{\n")?.strip_suffix("\n}")
}

fn mentions(code: &str, name: &str) -> bool {
    code.match_indices(name).any(|(at, _)| {
        let is_letter = |letter: char| letter.is_alphanumeric() || letter == '_';
        !code[..at].ends_with(is_letter) && !code[at + name.len()..].starts_with(is_letter)
    })
}

impl<'a> Translator<'_, 'a> {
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
            let term = match term {
                Some(term) => Ok(term),
                None => stop("takes more parameters"),
            };
            let term = match &parameter.initializer {
                Some(default) => term.and_then(|term| self.with_default(term, default)),
                None => term,
            };
            self.bind(&parameter.pattern, term);
        }
        match source.body {
            Body::Value(expression) => {
                let code = self.output(expression, output)?;
                Ok(match inside(&code) {
                    Some(block) => (block.into(), false),
                    None => (code, true),
                })
            }
            Body::Statements(statements) => {
                let code = self.block(statements, Some(output))?;
                let is_expression =
                    matches!(statements, [Statement::ReturnStatement(_)]) && !code.contains('\n');
                Ok((code, is_expression))
            }
        }
    }

    fn with_default(&mut self, term: Term, default: &Expression<'a>) -> Result<Term> {
        let is_empty = json::literal(default)
            .is_some_and(|value| value.as_object().is_some_and(serde_json::Map::is_empty));
        match term.kind {
            _ if is_empty => Ok(term),
            Kind::Json | Kind::Owned | Kind::Scalar => {
                let default = self.value(default)?;
                let default = self.by_reference(&default)?;
                Ok(Term::new(
                    format!("{}.defined_or({default})", term.code),
                    Kind::Owned,
                ))
            }
            Kind::Undefined => self.value(default),
            _ => Ok(term),
        }
    }

    fn bind(&mut self, pattern: &BindingPattern<'a>, term: Result<Term>) {
        match pattern {
            BindingPattern::BindingIdentifier(identifier) => {
                let symbol = identifier.symbol_id();
                let scoping = self.project.files[self.file].semantic.scoping();
                let local = match term {
                    _ if scoping.symbol_is_mutated(symbol) => {
                        Local::Unavailable(format!("changes the variable `{}`", identifier.name))
                    }
                    Ok(term) => Local::Term(term),
                    Err(Stop::Reason(reason)) => Local::Unavailable(reason),
                    Err(Stop::Throws) => Local::Unavailable("throws an error".into()),
                };
                self.locals.insert(symbol, local);
            }
            BindingPattern::ObjectPattern(pattern) => {
                let source = match term {
                    Ok(term) => Ok(term),
                    Err(Stop::Reason(reason)) => Err(reason),
                    Err(Stop::Throws) => Err("throws an error".into()),
                };
                for property in &pattern.properties {
                    let term = match (&source, json::key(&property.key)) {
                        (Ok(term), Some(key)) => self.member(term, &key),
                        (Err(reason), _) => stop(reason.clone()),
                        (_, None) => stop("has a computed key"),
                    };
                    self.bind(&property.value, term);
                }
                if let Some(rest) = &pattern.rest {
                    self.bind(&rest.argument, stop("collects the other properties"));
                }
            }
            BindingPattern::AssignmentPattern(pattern) => {
                let term = term.and_then(|term| self.with_default(term, &pattern.right));
                self.bind(&pattern.left, term);
            }
            BindingPattern::ArrayPattern(pattern) => {
                for element in &pattern.elements {
                    if let Some(element) = element.as_binding_pattern() {
                        self.bind(element, stop("takes a list apart"));
                    }
                }
            }
        }
    }

    fn identifier(&mut self, identifier: &IdentifierReference<'a>) -> Result<Term> {
        let name = identifier.name.as_str();
        let scoping = self.project.files[self.file].semantic.scoping();
        let Some(symbol) = scoping.get_reference(identifier.reference_id()).symbol_id() else {
            return match name {
                "undefined" => Ok(Term::undefined()),
                _ => stop(format!("uses `{name}`")),
            };
        };
        match self.locals.get(&symbol) {
            Some(Local::Term(term)) => return Ok(term.clone()),
            Some(Local::Unavailable(reason)) => return stop(reason.clone()),
            None => {}
        }
        let unknown = || stop(format!("uses `{name}`"));
        if scoping.symbol_is_mutated(symbol) {
            return stop(format!("uses the variable `{name}`, which changes"));
        }
        if let Resolved::Local(file, symbol) = self.project.resolve(self.file, symbol) {
            let own = &self.project.files[file];
            if own.semantic.scoping().symbol_is_mutated(symbol) {
                return stop(format!("uses the variable `{name}`, which changes"));
            }
            if let Some(initializer) = own.initializer(symbol) {
                match closure::environment(self.project, file, initializer) {
                    Environment::Unused => {}
                    Environment::Variable(code) => return Ok(Term::new(code, Kind::Text)),
                    Environment::Unclear => return unknown(),
                }
            }
        }
        let Some((_, value)) = self.environment.iter().find(|(own, _)| own == name) else {
            return unknown();
        };
        match self.graph.item(value) {
            Item::Undefined => Ok(Term::undefined()),
            Item::Plain(Value::String(text)) if is_from_environment(text) => unknown(),
            Item::Plain(value) => Ok(Term::constant(value.clone())),
            Item::Node(..) => Ok(Term {
                constant: value.clone(),
                ..Term::new(name, Kind::Data)
            }),
        }
    }

    fn member(&mut self, term: &Term, key: &str) -> Result<Term> {
        let find = |table: &'static [Member]| match table.iter().find(|(name, ..)| *name == key) {
            Some((_, code, kind)) => Ok(Term {
                is_place: term.is_place && !code.contains('('),
                ..Term::new(format!("{}{code}", term.code), *kind)
            }),
            None => stop(format!("reads `{key}`")),
        };
        match term.kind {
            Kind::Fields(table) => find(table),
            Kind::Request => find(REQUEST),
            Kind::Context => Ok(Term::new(
                format!("{}.get({})", term.code, quote(key)),
                Kind::Owned,
            )),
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
            Kind::Constant => Ok(match term.constant.get(key) {
                Some(value) => Term::constant(value.clone()),
                None => Term::undefined(),
            }),
            Kind::Data => {
                let found = self.graph.get(&term.constant, key).cloned();
                match found {
                    Some(value) if value.is_string() || value.is_number() => {
                        if value.as_str().is_some_and(is_from_environment) {
                            return stop(format!("reads `{key}` of `{}`", term.code));
                        }
                        Ok(Term::constant(value))
                    }
                    Some(value) if self.graph.object(&value).is_some() => Ok(Term {
                        constant: value,
                        ..Term::new(format!("{}.{key}", term.code), Kind::Data)
                    }),
                    _ => stop(format!("reads `{key}` of `{}`", term.code)),
                }
            }
            Kind::Unknown(name) => stop(format!("reads `{name}`")),
            _ => stop(format!("reads `{key}`")),
        }
    }

    fn name(&mut self, original: &str) -> String {
        let base = match snake(original) {
            name if name.is_empty() => "value".into(),
            name if is_keyword(&name) => format!("{name}_"),
            name => name,
        };
        let mut name = base.clone();
        let mut number = 2;
        while !self.names.insert(name.clone()) {
            name = format!("{base}_{number}");
            number += 1;
        }
        name
    }

    fn snippet(&self, expression: &impl GetSpan) -> String {
        let text = expression
            .span()
            .source_text(self.project.files[self.file].source);
        let line = text.lines().next().unwrap_or_default().trim();
        match line.char_indices().nth(40) {
            Some((end, _)) => format!("`{}…`", &line[..end]),
            None => format!("`{line}`"),
        }
    }
}

fn is_from_environment(text: &str) -> bool {
    std::env::vars().any(|(_, value)| value.len() > 5 && text.contains(&value))
}
