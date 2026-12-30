use oxc::{
    ast::{
        AstKind,
        ast::{
            Argument, AssignmentTarget, BindingPattern, CallExpression, Expression, NewExpression,
            Statement,
        },
    },
    semantic::{NodeId, SymbolId},
    span::GetSpan,
    syntax::operator::AssignmentOperator,
};

use super::{
    Kind, Local, Part, Result, Term, Translator,
    closures::outer_of,
    members::Member,
    outputs::{Output, as_result},
    part, stop,
    waits::{WAITS_IN_CALLBACK, only},
};
use crate::project::FileId;

const SIGNAL: &[Member] = &[("aborted", ".is_aborted()", Kind::Bool)];
const CONTROLLER: &[Member] = &[("signal", "", Kind::Fields(SIGNAL))];
const WAITED: &str = ".await?";

#[derive(Clone, Copy)]
pub struct Delay<'a> {
    pub time: &'a Expression<'a>,
    pub value: Option<&'a Expression<'a>>,
    fails: bool,
    timer: Option<SymbolId>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Promised {
    Value,
    Call,
}

enum Runner<'e, 'a> {
    Given(String),
    Limit(Delay<'a>),
    Work(&'e Expression<'a>),
}

pub fn new_controller() -> Term {
    Term::new("Aborter::new()", Kind::Fields(CONTROLLER))
}

pub fn is_controller(term: &Term) -> bool {
    term.kind == Kind::Fields(CONTROLLER)
}

pub fn is_signal(term: &Term) -> bool {
    term.kind == Kind::Fields(SIGNAL)
}

impl<'a> Translator<'_, 'a> {
    pub fn delayed(&self, new: &NewExpression<'a>) -> Option<Delay<'a>> {
        let own = self.delay_of(new)?;
        (!own.fails && own.timer.is_none()).then_some(own)
    }

    fn delay_of(&self, new: &NewExpression<'a>) -> Option<Delay<'a>> {
        let work = new.arguments.first().and_then(Argument::as_expression)?;
        let source = self.function_at(work)?;
        if self.snippet(&new.callee) != "`Promise`" {
            return None;
        }
        let name = |at: usize| {
            let own = source.parameters.items.get(at)?;
            own.pattern.get_identifier_name()
        };
        let (resolve, reject) = (name(0)?, name(1));
        let step = only(source.body)?.get_inner_expression();
        let (step, timer) = match step {
            Expression::AssignmentExpression(own) if own.operator == AssignmentOperator::Assign => {
                let AssignmentTarget::AssignmentTargetIdentifier(timer) = &own.left else {
                    return None;
                };
                (&own.right, Some(self.symbol(timer)?))
            }
            step => (step, None),
        };
        let Some(Part::Call(call)) = part(step) else {
            return None;
        };
        let [callback, time, rest @ ..] = call.arguments.as_slice() else {
            return None;
        };
        let (callback, time) = (callback.as_expression()?, time.as_expression()?);
        if !matches!(
            &*self.snippet(&call.callee),
            "`setTimeout`" | "`globalThis.setTimeout`"
        ) {
            return None;
        }
        let fails = |callee: &Expression<'a>| match callee.get_inner_expression() {
            Expression::Identifier(name) if name.name == resolve => Some(false),
            Expression::Identifier(name) if Some(name.name) == reject => Some(true),
            _ => None,
        };
        let (fails, given) = match fails(callback) {
            Some(fails) => (fails, rest),
            None => {
                let Some(Part::Call(done)) = part(only(self.function_at(callback)?.body)?) else {
                    return None;
                };
                (fails(&done.callee)?, done.arguments.as_slice())
            }
        };
        let value = match given {
            [] => None,
            [value] => Some(value.as_expression()?),
            _ => return None,
        };
        Some(Delay {
            time,
            value,
            fails,
            timer,
        })
    }

    pub fn is_limit_timer(&self, symbol: SymbolId) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let mut is_set = false;
        for reference in semantic.symbol_references(symbol) {
            let around = nodes.ancestor_kinds(reference.node_id());
            let is_known = match reference.is_write() {
                true => around.into_iter().any(|kind| match kind {
                    AstKind::NewExpression(new) => self
                        .delay_of(new)
                        .is_some_and(|own| own.timer == Some(symbol)),
                    _ => false,
                }),
                false => around.into_iter().any(|kind| match kind {
                    AstKind::CallExpression(call) => self.timer_cleared(call) == Some(symbol),
                    AstKind::IfStatement(own) => {
                        own.alternate.is_none() && self.only_clears(&own.consequent) == Some(symbol)
                    }
                    _ => false,
                }),
            };
            if !is_known {
                return false;
            }
            is_set |= reference.is_write();
        }
        is_set
    }

    fn timer_cleared(&self, call: &CallExpression<'a>) -> Option<SymbolId> {
        if !matches!(
            &*self.snippet(&call.callee),
            "`clearTimeout`" | "`globalThis.clearTimeout`"
        ) {
            return None;
        }
        match Self::first_argument(call)?.get_inner_expression() {
            Expression::Identifier(timer) => self.symbol(timer),
            _ => None,
        }
    }

    pub fn clears_limit(&self, call: &CallExpression<'a>) -> bool {
        self.timer_cleared(call)
            .is_some_and(|timer| self.is_limit_timer(timer))
    }

    fn only_clears(&self, statement: &Statement<'a>) -> Option<SymbolId> {
        let step = match statement {
            Statement::BlockStatement(block) => match block.body.as_slice() {
                [Statement::ExpressionStatement(only)] => &only.expression,
                _ => return None,
            },
            Statement::ExpressionStatement(only) => &only.expression,
            Statement::IfStatement(own) if own.alternate.is_none() => {
                return self.only_clears(&own.consequent);
            }
            _ => return None,
        };
        match part(step) {
            Some(Part::Call(call)) => self.timer_cleared(call),
            _ => None,
        }
    }

    pub fn ends_limit(&self, statement: &Statement<'a>) -> bool {
        self.only_clears(statement)
            .is_some_and(|timer| self.is_limit_timer(timer))
    }

    pub fn belongs_to_limit(&self, pattern: &BindingPattern<'a>) -> bool {
        pattern.get_binding_identifier().is_some_and(|name| {
            let symbol = name.symbol_id();
            self.is_raced(symbol) || self.is_limit_timer(symbol)
        })
    }

    pub fn is_raced(&self, symbol: SymbolId) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let mut references = semantic.symbol_references(symbol);
        let is_only = matches!((references.next(), references.next()), (Some(own), None)
            if self.is_runner(self.file, own.node_id()));
        let AstKind::VariableDeclarator(own) = semantic.symbol_declaration(symbol).kind() else {
            return false;
        };
        is_only
            && own
                .init
                .as_ref()
                .is_some_and(|init| match init.get_inner_expression() {
                    Expression::CallExpression(_) => true,
                    Expression::NewExpression(new) => self.delay_of(new).is_some(),
                    _ => false,
                })
            && matches!(nodes.parent_kind(own.node_id()), AstKind::VariableDeclaration(all)
                if all.kind.is_const())
    }

    fn is_runner(&self, file: FileId, node: NodeId) -> bool {
        let nodes = self.project.files[file].semantic.nodes();
        let list = outer_of(nodes, node);
        let AstKind::ArrayExpression(_) = nodes.kind(list) else {
            return false;
        };
        matches!(nodes.kind(outer_of(nodes, list)), AstKind::CallExpression(call)
            if is_race(call))
    }

    pub fn promised(&self, file: FileId, pattern: &BindingPattern<'a>) -> Option<Promised> {
        let name = pattern.get_binding_identifier()?;
        let semantic = &self.project.files[file].semantic;
        let nodes = semantic.nodes();
        let mut references = semantic.symbol_references(name.symbol_id());
        let (Some(only), None) = (references.next(), references.next()) else {
            return None;
        };
        let own = only.node_id();
        if self.is_runner(file, own) {
            return Some(Promised::Value);
        }
        let parent = outer_of(nodes, own);
        if let AstKind::CallExpression(call) = nodes.kind(parent)
            && call.arguments.is_empty()
            && self.is_runner(file, parent)
        {
            return Some(Promised::Call);
        }
        let at = nodes.kind(own).span();
        for kind in nodes.ancestor_kinds(own) {
            match kind {
                AstKind::ArrowFunctionExpression(_) | AstKind::Function(_) => return None,
                AstKind::TryStatement(own) if own.block.span.contains_inclusive(at) => {
                    return Some(Promised::Value);
                }
                AstKind::CallExpression(call)
                    if let Some(Part::Static(callee)) = part(&call.callee)
                        && callee.object.span().contains_inclusive(at)
                        && matches!(&*callee.property.name, "catch" | "finally") =>
                {
                    return Some(Promised::Value);
                }
                _ => {}
            }
        }
        None
    }

    pub fn given_promise(
        &mut self,
        argument: &Expression<'a>,
        file: FileId,
        pattern: &BindingPattern<'a>,
    ) -> Result<Option<Term>> {
        let code = match self.promised(file, pattern) {
            Some(Promised::Value) => {
                let Expression::CallExpression(_) = argument.get_inner_expression() else {
                    return Ok(None);
                };
                let term = self.try_out(|own| own.value(argument));
                if !matches!(term, Ok(term) if term.code.ends_with(WAITED)) {
                    return Ok(None);
                }
                self.detached(argument.span(), |own| {
                    own.output(argument, Output::FieldValue)
                })?
            }
            Some(Promised::Call) => match self.function_at(argument) {
                Some(source) if source.parameters.items.is_empty() => self
                    .detached(argument.span(), |own| {
                        own.body(source.body, Output::FieldValue)
                    })?,
                _ => return Ok(None),
            },
            None => return Ok(None),
        };
        Ok(Some(Term::new(code, Kind::Promise)))
    }

    pub fn race(&mut self, call: &CallExpression<'a>, list: &Expression<'a>) -> Result<Term> {
        let unknown = |own: &Self| stop(format!("calls {}", own.snippet(&call.callee)));
        if self.is_in_callback {
            return stop(WAITS_IN_CALLBACK);
        }
        let Expression::ArrayExpression(list) = list.get_inner_expression() else {
            return unknown(self);
        };
        let mut limit = None;
        let mut work = None;
        for element in &list.elements {
            let Some(element) = element.as_expression() else {
                return unknown(self);
            };
            let is_first = match self.runner(element) {
                Runner::Limit(own) => limit.replace(own).is_none(),
                own => work.replace(own).is_none(),
            };
            if !is_first {
                return stop("waits for the first of several things");
            }
        }
        let (Some(limit), Some(work)) = (limit, work) else {
            return stop("waits for the first of several things");
        };
        let mut kind = Kind::Owned;
        let work = match work {
            Runner::Given(name) => name,
            Runner::Work(value) => {
                let term = self.try_out(|own| own.awaited(value))?;
                if limit.fails && matches!(term.kind, Kind::Fetched | Kind::Found) {
                    kind = term.kind;
                }
                self.detached(value.span(), |own| match kind {
                    Kind::Owned => own.output(value, Output::FieldValue),
                    _ => Ok(as_result(&own.awaited(value)?.code)),
                })?
            }
            Runner::Limit(_) => return unknown(self),
        };
        let time = self.value(limit.time)?;
        let time = self.by_reference(&time)?;
        let term = self.wait(&format!("within({time}, {work})"), kind)?;
        let code = match (limit.fails, limit.value) {
            (true, None) => return stop("fails without an error"),
            (true, Some(error)) => {
                let error = self.error(error)?;
                format!("{}.ok_or_else(|| {error})?", term.code)
            }
            (false, None) => format!("{}.unwrap_or_default()", term.code),
            (false, Some(value)) => {
                let value = self.value(value)?;
                let is_simple = value.kind == Kind::Constant && !value.constant.is_string();
                let value = self.json_option(&value, true)?;
                match is_simple {
                    true => format!("{}.unwrap_or({value})", term.code),
                    false => format!("{}.unwrap_or_else(|| {value})", term.code),
                }
            }
        };
        Ok(Term { code, ..term })
    }

    fn runner<'e>(&self, element: &'e Expression<'a>) -> Runner<'e, 'a> {
        let given = |callee: &Expression<'a>| match self.local_of(callee) {
            Some(Local::Term(term)) => {
                let name = term.code.strip_suffix(WAITED)?;
                let is_name = name.chars().all(|own| own.is_alphanumeric() || own == '_');
                is_name.then(|| name.to_string())
            }
            _ => None,
        };
        match element.get_inner_expression() {
            Expression::NewExpression(new) if let Some(limit) = self.delay_of(new) => {
                return Runner::Limit(limit);
            }
            Expression::Identifier(name) => {
                if let Some(name) = given(element) {
                    return Runner::Given(name);
                }
                if let Some(symbol) = self.symbol(name)
                    && self.is_raced(symbol)
                    && let AstKind::VariableDeclarator(own) = self.project.files[self.file]
                        .semantic
                        .symbol_declaration(symbol)
                        .kind()
                    && let Some(init) = &own.init
                {
                    return self.runner(init);
                }
            }
            Expression::CallExpression(call) if call.arguments.is_empty() => {
                if let Some(name) = given(&call.callee) {
                    return Runner::Given(name);
                }
            }
            _ => {}
        }
        Runner::Work(element)
    }
}

fn is_race(call: &CallExpression<'_>) -> bool {
    matches!(part(&call.callee), Some(Part::Static(callee))
        if callee.property.name == "race"
            && matches!(callee.object.get_inner_expression(), Expression::Identifier(name)
                if name.name == "Promise"))
}
