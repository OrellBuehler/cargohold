use oxc::{
    ast::{
        AstKind,
        ast::{Argument, CallExpression, Expression, Statement, UnaryOperator},
    },
    semantic::{AstNodes, NodeId, SymbolId},
    span::{GetSpan, Span},
};

use super::{
    Body, Kind, Local, Part, Result, Source, Term, Translator,
    blocks::always_leaves,
    closures::{Work, outer_of},
    part, stop,
};
use crate::project::{FileId, Project};

const LATER: &[&str] = &["queueMicrotask", "setImmediate", "setTimeout"];

fn is_later(call: &CallExpression<'_>, names: &[&str]) -> bool {
    matches!(call.callee.get_inner_expression(), Expression::Identifier(name)
        if names.contains(&name.name.as_str()))
}

fn timer_of<'e, 'a>(expression: &'e Expression<'a>) -> Option<&'e CallExpression<'a>> {
    if let Expression::UnaryExpression(own) = expression.get_inner_expression()
        && own.operator == UnaryOperator::Void
    {
        return timer_of(&own.argument);
    }
    let Some(Part::Call(call)) = part(expression) else {
        return None;
    };
    match part(&call.callee) {
        Some(Part::Static(callee))
            if matches!(callee.property.name.as_str(), "ref" | "unref")
                && call.arguments.is_empty() =>
        {
            timer_of(&callee.object)
        }
        _ => is_later(call, LATER).then_some(call),
    }
}

fn is_last(nodes: &AstNodes<'_>, statement: NodeId, function: Span) -> bool {
    let own = nodes.kind(statement).span();
    let parent = nodes.parent_id(statement);
    let follows = |steps: &[Statement<'_>]| {
        let mut rest = steps.iter().skip_while(|step| step.span() != own).skip(1);
        rest.next().map(|next| match next {
            Statement::ReturnStatement(next) => next.argument.is_none(),
            _ => false,
        })
    };
    match nodes.kind(parent) {
        AstKind::BlockStatement(block) => {
            follows(&block.body).unwrap_or_else(|| is_last(nodes, parent, function))
        }
        AstKind::FunctionBody(body) => {
            follows(&body.statements).unwrap_or(true)
                && nodes.parent_kind(parent).span() == function
        }
        AstKind::IfStatement(_) => is_last(nodes, parent, function),
        _ => false,
    }
}

fn is_first_argument(nodes: &AstNodes<'_>, node: NodeId, names: &[&str]) -> bool {
    matches!(nodes.kind(outer_of(nodes, node)), AstKind::CallExpression(call)
        if is_later(call, names)
            && call.arguments.first().map(GetSpan::span) == Some(nodes.kind(node).span()))
}

pub fn is_started(nodes: &AstNodes<'_>, node: NodeId) -> bool {
    is_first_argument(nodes, node, LATER)
}

fn step_around(nodes: &AstNodes<'_>, node: NodeId) -> Option<NodeId> {
    let mut ancestors = nodes.ancestor_ids(node);
    ancestors.find(|own| matches!(nodes.kind(*own), AstKind::ExpressionStatement(_)))
}

impl<'a> Project<'a> {
    fn restarts(&self, file: FileId, symbol: SymbolId, source: &Source<'a>) -> bool {
        let semantic = &self.files[file].semantic;
        let nodes = semantic.nodes();
        let mut is_again = false;
        for reference in semantic.symbol_references(symbol) {
            let node = reference.node_id();
            if !source
                .span
                .contains_inclusive(semantic.reference_span(reference))
            {
                continue;
            }
            let is_timer = is_first_argument(nodes, node, &["setTimeout"])
                && step_around(nodes, node).is_some_and(|step| {
                    let AstKind::ExpressionStatement(own) = nodes.kind(step) else {
                        return false;
                    };
                    let timer = timer_of(&own.expression).and_then(|own| own.arguments.first());
                    timer.map(GetSpan::span) == Some(nodes.kind(node).span())
                        && is_last(nodes, step, source.span)
                });
            if !is_timer {
                return false;
            }
            is_again = true;
        }
        is_again
    }

    pub fn is_called_later(&self, file: FileId, call: NodeId, function: Span) -> bool {
        let semantic = &self.files[file].semantic;
        let nodes = semantic.nodes();
        for node in nodes.ancestor_ids(call) {
            if !matches!(
                nodes.kind(node),
                AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
            ) {
                continue;
            }
            if nodes.kind(node).span() == function {
                return false;
            }
            if is_started(nodes, node) {
                return true;
            }
            let name = match nodes.kind(node) {
                AstKind::Function(own) if own.is_declaration() => own.id.as_ref(),
                _ => match nodes.kind(outer_of(nodes, node)) {
                    AstKind::VariableDeclarator(own) => own.id.get_binding_identifier(),
                    _ => None,
                },
            };
            return name.is_some_and(|name| {
                let mut uses = semantic.symbol_references(name.symbol_id());
                uses.all(|own| is_started(nodes, own.node_id()))
            });
        }
        false
    }
}

impl<'a> Translator<'_, 'a> {
    fn own_timer(&self, callee: &Expression<'a>) -> Option<(SymbolId, Source<'a>)> {
        let Expression::Identifier(name) = callee.get_inner_expression() else {
            return None;
        };
        let symbol = self.symbol(name)?;
        let source = match self.locals.get(&symbol)? {
            Local::Function(source) | Local::OwnFunction(source) => *source,
            _ => return None,
        };
        let is_plain = source.parameters.items.is_empty() && source.parameters.rest.is_none();
        (is_plain && self.project.restarts(self.file, symbol, &source)).then_some((symbol, source))
    }

    pub fn started_again(
        &mut self,
        function: &Expression<'a>,
        delay: Option<&Expression<'a>>,
    ) -> Result<Option<String>> {
        let Some((symbol, source)) = self.own_timer(function) else {
            return Ok(None);
        };
        let code = self.in_background(delay, source.span, |own| {
            own.again = Some(symbol);
            let body = own.inside_loop(|own| own.steps_of(source.body))?;
            Ok(match body.strip_suffix("\ncontinue;") {
                Some(body) => format!("loop {{\n{body}\n}}"),
                None if always_leaves(&body) => format!("loop {{\n{body}\n}}"),
                None => format!("loop {{\n{body}\nbreak;\n}}"),
            })
        })?;
        Ok(Some(code))
    }

    pub fn started_now(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let Some((_, source)) = self.own_timer(&call.callee) else {
            return Ok(None);
        };
        let nodes = self.project.files[self.file].semantic.nodes();
        let step = step_around(nodes, call.node_id());
        let function = step.and_then(|step| {
            let mut around = nodes.ancestor_kinds(step);
            around.find(|own| {
                matches!(
                    own,
                    AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
                )
            })
        });
        let is_end = step
            .zip(function)
            .is_some_and(|(step, function)| is_last(nodes, step, function.span()));
        match source.is_async || is_end {
            true => self.started_again(&call.callee, None),
            false => Ok(None),
        }
    }

    pub fn next_run(&mut self, expression: &Expression<'a>) -> Result<Option<String>> {
        let Some(timer) = timer_of(expression).filter(|_| self.again.is_some()) else {
            return Ok(None);
        };
        let mut arguments = timer.arguments.iter().map(Argument::as_expression);
        let Some(Some(Expression::Identifier(name))) = arguments.next() else {
            return Ok(None);
        };
        if self.symbol(name) != self.again {
            return Ok(None);
        }
        let delay = match arguments.next().flatten() {
            Some(delay) => self.value(delay)?,
            None => Term::constant(0.into()),
        };
        Ok(Some(format!(
            "{};\ncontinue;",
            self.sleep_for(&delay)?.code
        )))
    }

    pub fn function_for_later(&mut self, argument: &Expression<'a>, work: Work) -> Result<Term> {
        let code = self.detached(argument.span(), |own| {
            let code = match own.function_at(argument) {
                Some(source) if !source.parameters.items.is_empty() => {
                    return stop("gives a function to another one in an unusual way");
                }
                Some(Source {
                    body: Body::Statements([]),
                    ..
                }) => String::new(),
                Some(source) => own.steps_of(source.body)?,
                None => {
                    let term = own.call_with(argument, &[])?;
                    format!("{};", term.code)
                }
            };
            Ok(format!("{code}\nOk(())"))
        })?;
        Ok(Term::new(code, Kind::Function(work)))
    }
}
