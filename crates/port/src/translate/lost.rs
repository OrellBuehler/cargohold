use std::collections::HashSet;

use oxc::{
    ast::{
        AstKind,
        ast::{
            ArrowFunctionBody, BindingPattern, CallExpression, Expression, IdentifierReference,
            ObjectPropertyKind, UnaryOperator,
        },
    },
    semantic::{Semantic, SymbolId},
    span::{GetSpan, Span},
};

use super::{
    HELPER, Kind, Part, Result, Source, Stop, Term, Translator, changes::is_storing, part, stop,
    values::bare, waits,
};
use crate::{json, project::FileId};

const LATER: &[&str] = &[
    "after",
    "queueMicrotask",
    "setImmediate",
    "setInterval",
    "setTimeout",
];
pub const NOTHING: &str = "None::<Value>";
pub const UNUSED: &str = "gives a function a value that it does not use";

impl Term {
    pub fn is_nothing(&self) -> bool {
        self.kind == Kind::Undefined && self.code == Self::undefined().code
    }

    pub fn into_line(self) -> String {
        match self.kind {
            Kind::Undefined => format!("{};", self.code),
            _ => format!("let _ = {};", bare(&self.code)),
        }
    }
}

pub struct Deed {
    span: Span,
    acts: bool,
    changes: bool,
}

pub fn deeds(semantic: &Semantic<'_>) -> Vec<Deed> {
    let is_known = |name: &IdentifierReference<'_>| {
        let reference = semantic.scoping().get_reference(name.reference_id());
        reference.symbol_id().is_some()
    };
    let mut deeds = Vec::new();
    for node in semantic.nodes().iter() {
        let (acts, changes) = match node.kind() {
            AstKind::AssignmentExpression(_)
            | AstKind::AwaitExpression(_)
            | AstKind::UpdateExpression(_) => (true, true),
            AstKind::CallExpression(call) => {
                let changes = match part(&call.callee) {
                    Some(Part::Static(callee)) => {
                        let method = callee.property.name.as_str();
                        is_storing(method) || ["assign", "clear", "delete"].contains(&method)
                    }
                    _ => matches!(call.callee.get_inner_expression(), Expression::Identifier(own)
                        if is_known(own)),
                };
                (true, changes)
            }
            AstKind::NewExpression(_) | AstKind::TaggedTemplateExpression(_) => (true, false),
            AstKind::UnaryExpression(unary) if unary.operator == UnaryOperator::Delete => {
                (true, true)
            }
            _ => continue,
        };
        deeds.push(Deed {
            span: node.kind().span(),
            acts,
            changes,
        });
    }
    deeds.sort_by_key(|own| own.span.start);
    deeds
}

impl<'a> Translator<'_, 'a> {
    pub fn acts(&self, term: &Term) -> bool {
        const STEPS: [&str; 8] = [
            HELPER,
            ")?",
            ";\n",
            "random",
            ".splice",
            ".take_first(",
            ".take_last(",
            "log::",
        ];
        let code = &term.code;
        let calls = |name: &String| code.contains(&format!("{name}("));
        !term.is_place
            && (waits(code)
                || STEPS.iter().any(|step| code.contains(step))
                || self.functions.values().any(|own| calls(&own.name)))
    }

    fn deeds_in(&self, span: Span) -> impl Iterator<Item = &Deed> {
        let deeds = &self.project.files[self.file].deeds;
        let from = deeds.partition_point(|own| own.span.start < span.start);
        let near = deeds[from..].iter();
        near.take_while(move |own| own.span.start < span.end)
            .filter(move |own| own.span.end <= span.end)
    }

    fn has_changes(&self, span: Span) -> bool {
        self.deeds_in(span).any(|own| own.changes)
    }

    pub fn may_act(&self, expression: &Expression<'a>) -> bool {
        let own = expression.get_inner_expression();
        !matches!(
            own,
            Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_)
        ) && self.deeds_in(own.span()).any(|own| own.acts)
    }

    pub fn is_unused(&self, pattern: &BindingPattern<'a>) -> bool {
        self.are_unused(pattern, &mut HashSet::new())
    }

    fn are_unused(&self, pattern: &BindingPattern<'a>, seen: &mut HashSet<SymbolId>) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        pattern.get_binding_identifiers().iter().all(|name| {
            let symbol = name.symbol_id();
            !seen.insert(symbol)
                || semantic.symbol_references(symbol).all(|reference| {
                    let own = nodes.get_node(reference.node_id()).kind().span();
                    let around = nodes.ancestor_kinds(reference.node_id());
                    let declarator = around.into_iter().find_map(|kind| match kind {
                        AstKind::VariableDeclarator(own)
                            if !own.span.contains_inclusive(name.span) =>
                        {
                            Some(own)
                        }
                        _ => None,
                    });
                    declarator.is_some_and(|declarator| {
                        let start = declarator.init.as_ref();
                        start.is_some_and(|start| start.span().contains_inclusive(own))
                            && self.are_unused(&declarator.id, seen)
                    })
                })
        })
    }

    pub fn unless_lost(
        &self,
        (inner, pattern): (&Self, &BindingPattern<'a>),
        value: &Expression<'a>,
        term: Result<Term>,
    ) -> Result<Result<Term>> {
        match term {
            Err(Stop::Reason(reason)) if !(inner.is_unused(pattern) && self.may_act(value)) => {
                Ok(Err(Stop::Reason(reason)))
            }
            Err(stop) => Err(stop),
            term => Ok(term),
        }
    }

    pub fn uses_all(
        &self,
        call: &CallExpression<'a>,
        (file, source): (FileId, &Source<'a>),
    ) -> Result<()> {
        for (at, argument) in call.arguments.iter().enumerate() {
            let Some(argument) = argument.as_expression().filter(|own| self.may_act(own)) else {
                continue;
            };
            let parameter = match source.parameters.items.get(at) {
                Some(parameter) => parameter,
                None if source.parameters.rest.is_some() => continue,
                None => return stop(UNUSED),
            };
            let Expression::ObjectExpression(object) = argument.get_inner_expression() else {
                continue;
            };
            if self.project.takes_options(file, parameter, None) {
                continue;
            }
            let keys: Vec<Option<String>> = match &parameter.pattern {
                BindingPattern::ObjectPattern(pattern) if pattern.rest.is_none() => {
                    let keys = pattern.properties.iter();
                    keys.map(|own| json::key(&own.key)).collect()
                }
                _ => match self.project.parts_of(file, parameter) {
                    Some(keys) => keys.into_iter().map(Some).collect(),
                    None => continue,
                },
            };
            let is_taken = |key: Option<String>| key.is_some() && keys.contains(&key);
            let is_lost = object.properties.iter().any(|property| match property {
                ObjectPropertyKind::ObjectProperty(own) => {
                    self.may_act(&own.value) && !is_taken(json::key(&own.key))
                }
                _ => false,
            });
            if is_lost {
                return stop(UNUSED);
            }
        }
        Ok(())
    }

    pub fn once(&mut self, pattern: &BindingPattern<'a>, term: Term) -> Result<Term> {
        let is_declared = match self.acts(&term) {
            true if self.is_unused(pattern) => {
                self.first.push(term.into_line());
                return Ok(Term::undefined());
            }
            true => !self.is_used_at_once(pattern),
            false if happens_once(&term) && self.references(pattern) != Some(1) => true,
            false if is_computed(&term) && self.is_used_later(pattern) => true,
            false => is_result(&term) && self.is_used_after_steps(pattern),
        };
        if !is_declared {
            return Ok(term);
        }
        let mut first = std::mem::take(&mut self.first);
        let term = self.declare(pattern, Ok(term), &mut first);
        self.first = first;
        term
    }

    fn references(&self, pattern: &BindingPattern<'a>) -> Option<usize> {
        let own = pattern.get_binding_identifier()?;
        let semantic = &self.project.files[self.file].semantic;
        Some(semantic.symbol_references(own.symbol_id()).count())
    }

    fn is_used_later(&self, pattern: &BindingPattern<'a>) -> bool {
        let Some(own) = pattern.get_binding_identifier() else {
            return false;
        };
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let mut references = semantic.symbol_references(own.symbol_id());
        references.any(|reference| {
            let mut around = nodes.ancestor_ids(reference.node_id());
            let around = around.by_ref().take_while(|id| match nodes.kind(*id) {
                AstKind::ArrowFunctionExpression(own) => {
                    !own.params.span.contains_inclusive(pattern.span())
                }
                AstKind::Function(own) => !own.params.span.contains_inclusive(pattern.span()),
                _ => true,
            });
            let mut functions = around.filter(|id| {
                matches!(
                    nodes.kind(*id),
                    AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
                )
            });
            functions.any(|id| {
                let AstKind::CallExpression(call) = nodes.parent_kind(id) else {
                    return false;
                };
                match part(&call.callee) {
                    Some(Part::Static(callee)) => {
                        ["catch", "finally", "then"].contains(&&*callee.property.name)
                    }
                    _ => matches!(call.callee.get_inner_expression(), Expression::Identifier(own)
                        if LATER.contains(&&*own.name)),
                }
            })
        })
    }

    fn is_used_after_steps(&self, pattern: &BindingPattern<'a>) -> bool {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let Some(own) = pattern.get_binding_identifier() else {
            return false;
        };
        let around = nodes.ancestor_kinds(semantic.scoping().symbol_declaration(own.symbol_id()));
        let body = around.into_iter().find_map(|kind| match kind {
            AstKind::ArrowFunctionExpression(own) => Some(own.body.span()),
            AstKind::Function(own) => own.body.as_ref().map(|body| body.span),
            _ => None,
        });
        body.is_some_and(|body| self.has_changes(body)) && !self.is_used_at_once(pattern)
    }

    pub fn is_used_at_once(&self, pattern: &BindingPattern<'a>) -> bool {
        let Some(own) = pattern.get_binding_identifier() else {
            return false;
        };
        let semantic = &self.project.files[self.file].semantic;
        let mut references = semantic.symbol_references(own.symbol_id());
        let (Some(reference), None) = (references.next(), references.next()) else {
            return false;
        };
        let nodes = semantic.nodes();
        let used = nodes.get_node(reference.node_id()).kind().span();
        let has = |span: Span| span.contains_inclusive(used);
        let is_after_steps = |own: Span| {
            self.deeds_in(own)
                .any(|own| own.changes && own.span.end <= used.start)
        };
        for kind in nodes.ancestor_kinds(reference.node_id()) {
            let is_first = match kind {
                AstKind::ArrowFunctionExpression(own) => {
                    let is_first = match &own.body {
                        ArrowFunctionBody::FunctionBody(body) => {
                            let first = body.statements.first();
                            first.is_some_and(|first| has(first.span()))
                        }
                        _ => true,
                    };
                    return is_first
                        && own.params.span.contains_inclusive(pattern.span())
                        && !is_after_steps(own.body.span());
                }
                AstKind::Function(own) => {
                    let first = own.body.as_ref().and_then(|body| body.statements.first());
                    return own.params.span.contains_inclusive(pattern.span())
                        && first.is_some_and(|first| has(first.span()))
                        && !is_after_steps(own.span);
                }
                AstKind::ChainExpression(own) => own.span.start == used.start,
                AstKind::ConditionalExpression(own) => has(own.test.span()),
                AstKind::LogicalExpression(own) => has(own.left.span()),
                AstKind::IfStatement(own) => has(own.test.span()),
                AstKind::ForOfStatement(own) => has(own.right.span()),
                AstKind::ForInStatement(own) => has(own.right.span()),
                AstKind::SwitchStatement(own) => has(own.discriminant.span()),
                AstKind::ForStatement(_)
                | AstKind::WhileStatement(_)
                | AstKind::DoWhileStatement(_)
                | AstKind::TryStatement(_) => false,
                _ => true,
            };
            if !is_first {
                return false;
            }
        }
        false
    }
}

fn is_result(term: &Term) -> bool {
    !term.is_place
        && !matches!(
            term.kind,
            Kind::Constant | Kind::Data | Kind::Function(_) | Kind::Undefined
        )
}

fn is_computed(term: &Term) -> bool {
    let (start, is_called) = match term.code.split_once('(') {
        Some((start, _)) => (start, true),
        None => (term.code.as_str(), false),
    };
    let is_path = |letter: char| letter.is_alphanumeric() || matches!(letter, '_' | '.');
    let starts_with_place = start.chars().all(is_path) && (start.contains('.') || !is_called);
    is_result(term) && !starts_with_place
}

pub fn happens_once(term: &Term) -> bool {
    const STEPS: [&str; 3] = [".parse(", ".safe_parse(", "Document::new()"];
    !term.is_place && STEPS.iter().any(|step| term.code.contains(step))
}
