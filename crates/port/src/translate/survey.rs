use std::fmt;

use oxc::{
    ast::{
        AstKind,
        ast::{CallExpression, Expression},
    },
    semantic::SymbolId,
    span::{GetSpan, Span},
};
use serde_json::Value;

use super::{Part, Source, Stop, Translator, calls::single, part, translate};
use crate::{
    graph::{Graph, Node},
    project::{FileId, Project},
    shapes::Signature,
};

const MAX_BLOCKERS: usize = 100;
const MAX_STEPS: usize = 12;

pub type Place = (FileId, Span);

#[derive(Clone, Debug)]
pub struct Reason {
    pub text: String,
    pub through: Vec<String>,
    pub place: Option<Place>,
    is_unclear: bool,
    outside_of: usize,
}

impl Reason {
    pub fn through(mut self, called: impl Into<String>) -> Self {
        match self.outside_of.checked_sub(1) {
            Some(left) => self.outside_of = left,
            None => self.through.insert(0, called.into()),
        }
        self
    }

    pub fn outside(mut self) -> Self {
        self.outside_of += 1;
        self
    }

    pub fn is(&self, text: &str) -> bool {
        self.through.is_empty() && self.text == text
    }
}

impl From<String> for Reason {
    fn from(text: String) -> Self {
        Self {
            text,
            through: Vec::new(),
            place: None,
            is_unclear: false,
            outside_of: 0,
        }
    }
}

impl From<&str> for Reason {
    fn from(text: &str) -> Self {
        text.to_string().into()
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for called in &self.through {
            write!(f, "{called}, which ")?;
        }
        f.write_str(&self.text)
    }
}

pub fn blockers(
    project: &Project<'_>,
    graph: &Graph,
    node: &Node,
    signature: &Signature,
    is_positional: bool,
    checked: Option<&Value>,
    first: Reason,
) -> Vec<Reason> {
    let mut next = Some(first);
    let mut found = Vec::new();
    while let Some(reason) = next.take() {
        let is_new = reason
            .place
            .is_some_and(|place| project.gaps.borrow_mut().insert(place));
        let is_known = found
            .iter()
            .any(|own: &Reason| own.to_string() == reason.to_string());
        if !reason.is_unclear && !is_known {
            found.push(reason);
        }
        if is_new && found.len() < MAX_BLOCKERS {
            next = translate(project, graph, node, signature, is_positional, checked).err();
        }
    }
    project.gaps.borrow_mut().clear();
    project.unclear.borrow_mut().clear();
    found
}

impl<'a> Translator<'_, 'a> {
    pub fn is_gap(&self, expression: &Expression<'a>) -> bool {
        self.is_gap_at(expression.get_inner_expression().span())
    }

    pub fn is_gap_at(&self, span: Span) -> bool {
        let gaps = self.project.gaps.borrow();
        !gaps.is_empty() && gaps.contains(&(self.file, span))
    }

    pub fn at(&self, reason: impl Into<Reason>, span: Span) -> Reason {
        Reason {
            place: Some((self.file, span)),
            ..reason.into()
        }
    }

    pub fn placed(&mut self, stop: Stop, expression: &Expression<'a>) -> Stop {
        match stop {
            Stop::Reason(reason) if reason.place.is_none() => Stop::Reason(Reason {
                is_unclear: !self.project.gaps.borrow().is_empty() && self.follows(expression),
                ..self.at(reason, expression.get_inner_expression().span())
            }),
            stop => stop,
        }
    }

    fn follows(&mut self, expression: &Expression<'a>) -> bool {
        match expression.get_inner_expression() {
            Expression::BinaryExpression(binary) => {
                self.is_unknown(&binary.left, 0) || self.is_unknown(&binary.right, 0)
            }
            Expression::UnaryExpression(unary) => self.is_unknown(&unary.argument, 0),
            _ => self.is_unknown(expression, 0),
        }
    }

    fn is_unknown(&mut self, expression: &Expression<'a>, steps: usize) -> bool {
        if steps > MAX_STEPS {
            return false;
        }
        if self.is_gap(expression) {
            return true;
        }
        let steps = steps + 1;
        match part(expression) {
            Some(Part::Static(member)) => return self.is_unknown(&member.object, steps),
            Some(Part::Computed(member)) => return self.is_unknown(&member.object, steps),
            Some(Part::Call(call)) => {
                let Some((file, source)) = self.function_called(&call.callee) else {
                    return self.is_unknown(&call.callee, steps);
                };
                let mut inner = self.nested();
                inner.file = file;
                let returned = inner.returned_by(&source);
                return returned.iter().any(|value| inner.is_unknown(value, steps));
            }
            None => {}
        }
        match expression.get_inner_expression() {
            Expression::AwaitExpression(awaited) => self.is_unknown(&awaited.argument, steps),
            Expression::LogicalExpression(logical) => {
                self.is_unknown(&logical.left, steps) || self.is_unknown(&logical.right, steps)
            }
            Expression::ConditionalExpression(own) => {
                self.is_unknown(&own.consequent, steps) || self.is_unknown(&own.alternate, steps)
            }
            Expression::Identifier(identifier) => {
                let Some(symbol) = self.symbol(identifier) else {
                    return false;
                };
                let semantic = &self.project.files[self.file].semantic;
                let node = semantic.symbol_declaration(symbol);
                let kinds = semantic.nodes().ancestor_kinds(node.id());
                let parameter =
                    std::iter::once(node.kind())
                        .chain(kinds)
                        .find_map(|kind| match kind {
                            AstKind::FormalParameter(own) => Some(own.span),
                            _ => None,
                        });
                let unclear = &self.project.unclear;
                if parameter.is_some_and(|own| unclear.borrow().contains(&(self.file, own))) {
                    return true;
                }
                let origin = self.origin(symbol);
                origin.is_some_and(|origin| self.is_unknown(origin, steps))
            }
            _ => false,
        }
    }

    pub fn note_unclear(&mut self, call: &CallExpression<'a>) {
        if self.project.gaps.borrow().is_empty() {
            return;
        }
        let Some((file, source)) = self.function_called(&call.callee) else {
            return;
        };
        for (parameter, argument) in source.parameters.items.iter().zip(&call.arguments) {
            if let Some(argument) = argument.as_expression()
                && self.is_unknown(argument, 0)
            {
                let mut unclear = self.project.unclear.borrow_mut();
                unclear.insert((file, parameter.span));
            }
        }
    }

    fn returned_by(&self, source: &Source<'a>) -> Vec<&'a Expression<'a>> {
        if let Some(value) = single(source.body) {
            return vec![value];
        }
        let nodes = self.project.files[self.file].semantic.nodes();
        let returned = nodes.iter().filter_map(|node| match node.kind() {
            AstKind::ReturnStatement(own) if source.span.contains_inclusive(own.span) => {
                let around = nodes.ancestor_kinds(node.id()).find(|kind| {
                    matches!(
                        kind,
                        AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
                    )
                });
                own.argument
                    .as_ref()
                    .filter(|_| around.is_some_and(|around| around.span() == source.span))
            }
            _ => None,
        });
        returned.collect()
    }

    fn origin(&self, symbol: SymbolId) -> Option<&'a Expression<'a>> {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let node = semantic.symbol_declaration(symbol);
        let mut kinds = std::iter::once(node.kind()).chain(nodes.ancestor_kinds(node.id()));
        let mut parameter = None;
        kinds.find_map(|kind| match kind {
            AstKind::VariableDeclarator(own) => own.init.as_ref().map(Some),
            AstKind::ForOfStatement(own) => Some(Some(&own.right)),
            AstKind::FormalParameter(own) => {
                parameter = Some(own.span);
                None
            }
            AstKind::CallExpression(call) => Some(parameter.map(|_| &call.callee)),
            AstKind::FunctionBody(_) | AstKind::Program(_) => Some(None),
            _ => None,
        })?
    }
}
