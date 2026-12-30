use std::collections::HashSet;

use oxc::{
    ast::{
        AstKind,
        ast::{
            ArrowFunctionBody, BindingPattern, CallExpression, Expression, ObjectPropertyKind,
            UnaryOperator,
        },
    },
    semantic::SymbolId,
    span::{GetSpan, Span},
};

use super::{HELPER, Kind, Result, Source, Stop, Term, Translator, stop, values::bare, waits};
use crate::{json, project::FileId};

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

    pub fn may_act(&self, expression: &Expression<'a>) -> bool {
        let own = expression.get_inner_expression();
        if matches!(
            own,
            Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_)
        ) {
            return false;
        }
        let nodes = self.project.files[self.file].semantic.nodes();
        nodes.iter().any(|node| {
            let acts = match node.kind() {
                AstKind::AssignmentExpression(_)
                | AstKind::AwaitExpression(_)
                | AstKind::CallExpression(_)
                | AstKind::NewExpression(_)
                | AstKind::TaggedTemplateExpression(_)
                | AstKind::UpdateExpression(_) => true,
                AstKind::UnaryExpression(unary) => unary.operator == UnaryOperator::Delete,
                _ => false,
            };
            acts && own.span().contains_inclusive(node.kind().span())
        })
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
            true if term.kind == Kind::Link && !waits(&term.code) => false,
            true => !self.is_used_at_once(pattern),
            false => happens_once(&term) && self.references(pattern) != Some(1),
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

    fn is_used_at_once(&self, pattern: &BindingPattern<'a>) -> bool {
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
                    return is_first && own.params.span.contains_inclusive(pattern.span());
                }
                AstKind::Function(own) => {
                    let first = own.body.as_ref().and_then(|body| body.statements.first());
                    return own.params.span.contains_inclusive(pattern.span())
                        && first.is_some_and(|first| has(first.span()));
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

pub fn happens_once(term: &Term) -> bool {
    const STEPS: [&str; 3] = [".parse(", ".safe_parse(", "Document::new()"];
    !term.is_place && STEPS.iter().any(|step| term.code.contains(step))
}
