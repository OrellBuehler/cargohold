use std::collections::HashSet;

use oxc::{
    ast::{
        AstKind,
        ast::{BindingPattern, CallExpression, Expression, Statement},
    },
    semantic::SymbolId,
};

use super::{
    Body, Kind, Local, Mode, Output, Result, Source, Stop, Term, Translator, is_whole, mentions,
    passed, source_of, stop, values::Property, waits,
};
use crate::{
    json,
    project::{FileId, Project},
};

const MARK: char = '\u{1}';
const MAX_ATTEMPTS: usize = 4;

#[derive(Clone, Default)]
pub struct Function {
    pub name: String,
    code: String,
    kinds: Vec<Kind>,
    outer: Vec<Outer>,
    returns: bool,
    throws: bool,
    waits: bool,
}

#[derive(Clone)]
struct Outer {
    name: String,
    code: String,
    is_changed: bool,
    is_copied: bool,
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

    pub fn is_own_function(&mut self, callee: &Expression<'a>) -> bool {
        match self.function_called(callee) {
            Some((file, source)) => self.calls_itself(file, &source),
            None => false,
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

    fn function_called(&mut self, callee: &Expression<'a>) -> Option<(FileId, Source<'a>)> {
        if let Some(source) = self.local_function(callee) {
            return Some((self.file, source));
        }
        let Expression::Identifier(name) = callee.get_inner_expression() else {
            return None;
        };
        let depth = std::mem::take(&mut self.depth);
        let helper = self.helper_named(name.name.as_str());
        self.depth = depth;
        let (inner, source) = helper.ok()?;
        Some((inner.file, source))
    }

    pub fn call_own(&mut self, call: &CallExpression<'a>) -> Result<Option<Term>> {
        if !self.is_own_function(&call.callee) {
            return Ok(None);
        }
        let mut arguments = Vec::new();
        for argument in &call.arguments {
            match argument.as_expression() {
                Some(argument) => arguments.push(argument),
                None => return stop("spreads a list"),
            }
        }
        let Some((_, source)) = self.function_called(&call.callee) else {
            return Ok(None);
        };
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
                        Some(value) => self.value(value)?,
                        None => Term::undefined(),
                    }
                }
                (Some(argument), Some(key), _) => {
                    let term = self.value(argument)?;
                    self.member(&term, key)?
                }
                (Some(argument), None, _) => self.value(argument)?,
            });
        }
        self.call_slots(&call.callee, &given).map(Some)
    }

    pub fn call_with(&mut self, callee: &Expression<'a>, given: &[Term]) -> Result<Term> {
        let Some((_, source)) = self.function_called(callee) else {
            return stop(format!("calls {}", self.snippet(callee)));
        };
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
        if !self.functions.contains_key(&key) {
            let kinds = given.iter().map(|term| match term.kind {
                kind @ (Kind::Cms | Kind::Request) => kind,
                _ => Kind::Json,
            });
            self.define(callee, key, &source, kinds.collect())?;
        }
        let function = self.functions[&key].clone();
        let mut arguments = Vec::new();
        for (term, kind) in given.iter().zip(&function.kinds) {
            let whole = |code: &str| {
                let inner = code.strip_prefix("Some(")?.strip_suffix(')')?;
                is_whole(inner).then(|| format!("Some(&{inner})"))
            };
            arguments.push(match term.kind {
                own if *kind != Kind::Json => match own == *kind && term.is_place {
                    true => format!("&{}", term.code),
                    false => return stop("calls a function with different values"),
                },
                Kind::Json => term.code.clone(),
                Kind::Undefined => "None".into(),
                Kind::Item if term.is_place => format!("Some(&{})", term.code),
                Kind::Owned => format!("{}.as_ref()", term.code),
                _ => {
                    let code = self.json_option(term, false)?;
                    whole(&code).unwrap_or_else(|| format!("{code}.as_ref()"))
                }
            });
        }
        let is_inside = function.code.is_empty();
        if !is_inside && self.captures.is_some() && !function.outer.is_empty() {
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
        let mark = if is_inside {
            format!("{MARK}")
        } else {
            String::new()
        };
        let code = format!("{}({mark}{})", function.name, all.join(", "));
        let kind = if function.returns {
            Kind::Owned
        } else {
            Kind::Undefined
        };
        if function.waits {
            return self.wait(&code, kind);
        }
        if function.throws {
            self.must_throw()?;
            return Ok(Term::new(format!("{code}?"), kind));
        }
        Ok(Term::new(code, kind))
    }

    fn define(
        &mut self,
        callee: &Expression<'a>,
        key: Key,
        source: &Source<'a>,
        kinds: Vec<Kind>,
    ) -> Result<()> {
        let Expression::Identifier(called) = callee.get_inner_expression() else {
            return stop("calls an unnamed function");
        };
        let mut function = Function {
            name: self.name(called.name.as_str()),
            kinds,
            returns: match source.body {
                Body::Value(_) => true,
                Body::Statements(statements) => returns_value(statements),
            },
            ..Function::default()
        };
        let names = self.names.clone();
        for _ in 0..MAX_ATTEMPTS {
            self.functions.insert(key, function.clone());
            self.names = names.clone();
            let result = self.defined(callee, key, source, &function);
            match result {
                Ok(defined) => {
                    let waits = defined.code.contains("BoxFuture<");
                    if waits == function.waits {
                        self.functions.insert(key, defined);
                        return Ok(());
                    }
                    function.waits = waits;
                    function.throws = waits;
                }
                Err(Stop::Throws) if !function.throws => function.throws = true,
                Err(Stop::Reason(_))
                    if function.returns && matches!(source.body, Body::Value(_)) =>
                {
                    function.returns = false;
                }
                Err(error) => {
                    self.functions.remove(&key);
                    return Err(match error {
                        Stop::Reason(reason) => {
                            Stop::Reason(format!("calls `{}`, which {reason}", called.name))
                        }
                        error => error,
                    });
                }
            }
        }
        self.functions.remove(&key);
        stop(format!("calls `{}`", called.name))
    }

    fn defined(
        &mut self,
        callee: &Expression<'a>,
        key: Key,
        source: &Source<'a>,
        function: &Function,
    ) -> Result<Function> {
        let mode = Mode {
            throws: function.throws,
            ..Mode::default()
        };
        let mut inner = match self.local_function(callee) {
            Some(_) => self.separate(mode),
            None => {
                let Expression::Identifier(name) = callee.get_inner_expression() else {
                    return stop("calls an unnamed function");
                };
                let (mut inner, _) = self.helper_named(name.name.as_str())?;
                inner.mode = mode;
                inner
            }
        };
        inner.is_in_callback = false;
        inner.lent.clear();
        inner.functions = self.functions.clone();
        inner.names = HashSet::from([function.name.clone()]);
        if let Some(captures) = &mut inner.captures {
            captures.can_change = true;
        }
        let mut parameters = Vec::new();
        for (slot, kind) in slots(source).iter().zip(&function.kinds) {
            let name = inner.name(match (slot.pattern.get_binding_identifier(), &slot.key) {
                _ if *kind == Kind::Cms => "cms",
                (Some(name), _) => name.name.as_str(),
                (None, Some(key)) => key,
                (None, None) => "source",
            });
            let mut term = Term::place(&*name, *kind);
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
        let code = match (function.returns, source.body) {
            (true, body) => inner.body(body, Output::FieldValue)?,
            (false, Body::Value(value)) => inner.quiet_steps(Body::Value(value))?,
            (false, body) => inner.body(body, Output::Unit)?,
        };
        let code = match (function.returns, source.body) {
            (false, Body::Value(_)) if function.throws => format!("{code}\nOk(())"),
            _ => code,
        };
        let code = inner.with_changes(inner.with_first(code));
        let is_waiting = waits(&code);
        let mut outer = Vec::new();
        let mut types = Vec::new();
        let taken = inner
            .captures
            .map(|captures| captures.taken)
            .unwrap_or_default();
        let life = if is_waiting { "'f " } else { "" };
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
            });
        }
        let mut shared: Vec<&str> = outer
            .iter()
            .filter(|own| !own.is_changed)
            .map(|own| own.name.as_str())
            .collect();
        for (name, kind) in parameters.iter().zip(&function.kinds) {
            let place = match mentions(&code, name) {
                true => name.clone(),
                false => format!("_{name}"),
            };
            types.push(match kind {
                Kind::Cms => format!("{place}: &{life}Cms"),
                Kind::Request => format!("{place}: &{life}Req"),
                _ => format!("{place}: Option<&{life}Value>"),
            });
            if *kind != Kind::Json {
                shared.push(name);
            }
        }
        let given: String = outer.iter().map(|own| format!("{}, ", own.name)).collect();
        let mut code = code.replace(MARK, &given);
        for name in shared {
            code = passed(&code, name);
        }
        for own in outer.iter().filter(|own| own.is_changed) {
            let lines =
                code.split('\n')
                    .map(|line| match line.starts_with(&format!("{} = ", own.name)) {
                        true => format!("*{line}"),
                        false => line.into(),
                    });
            code = lines.collect::<Vec<_>>().join("\n");
        }
        let output = if function.returns {
            "Option<Value>"
        } else {
            "()"
        };
        let output = match function.throws {
            true => format!("Result<{output}>"),
            false => output.into(),
        };
        let name = &function.name;
        let types = types.join(", ");
        let code = match (is_waiting, output.as_str()) {
            (true, _) => {
                format!(
                    "fn {name}<'f>({types}) -> BoxFuture<'f, {output}> {{\nBox::pin(async move {{\n{code}\n}})\n}}"
                )
            }
            (false, "()") => format!("fn {name}({types}) {{\n{code}\n}}"),
            (false, _) => format!("fn {name}({types}) -> {output} {{\n{code}\n}}"),
        };
        self.functions.extend(
            inner
                .functions
                .into_iter()
                .filter(|(own, inner)| *own != key && !inner.code.is_empty()),
        );
        Ok(Function {
            code,
            outer,
            ..function.clone()
        })
    }

    pub fn with_functions(&self, code: String) -> String {
        let functions: Vec<&str> = self
            .functions
            .values()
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
