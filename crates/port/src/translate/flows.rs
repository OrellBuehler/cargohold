use oxc::{
    ast::{
        AstKind,
        ast::{AssignmentTarget, BindingPattern, CallExpression, Expression, PropertyKey},
    },
    semantic::{NodeId, SymbolId},
    span::{GetSpan, Span},
    syntax::operator::{BinaryOperator, LogicalOperator, UnaryOperator},
};

use super::{
    Kind, Part, Result, Sink, Term, Translator, calls::MAX_DEPTH, functions::function_of, part,
};
use crate::project::{FileId, Project, Resolved};

const UNREAD: &[&str] = &["constructor", "stack", "toString", "valueOf"];

type Seen = Vec<(FileId, SymbolId)>;

fn is_nothing(expression: &Expression<'_>) -> bool {
    match expression.get_inner_expression() {
        Expression::Identifier(name) => name.name == "undefined",
        Expression::NullLiteral(_) => true,
        _ => false,
    }
}

fn is_logger(expression: &Expression<'_>) -> bool {
    match (expression.get_inner_expression(), part(expression)) {
        (Expression::Identifier(name), _) => name.name == "console",
        (_, Some(Part::Static(member))) => member.property.name == "logger",
        _ => false,
    }
}

impl<'a> Project<'a> {
    fn is_read_by_parts(&self, file: FileId, node: NodeId, seen: &mut Seen) -> bool {
        let nodes = self.files[file].semantic.nodes();
        let (node, outer) = self.around(file, node);
        let own = nodes.kind(node).span();
        match nodes.kind(outer) {
            AstKind::StaticMemberExpression(member) => {
                let (user, around) = self.around(file, outer);
                let user = nodes.kind(user).span();
                let is_changed = match nodes.kind(around) {
                    AstKind::AssignmentExpression(assignment) => assignment.left.span() == user,
                    AstKind::CallExpression(call) => call.callee.span() == user,
                    AstKind::UnaryExpression(unary) => unary.operator == UnaryOperator::Delete,
                    AstKind::UpdateExpression(_) => true,
                    _ => false,
                };
                !is_changed && !UNREAD.contains(&&*member.property.name)
            }
            AstKind::AwaitExpression(_) | AstKind::ChainExpression(_) => {
                self.is_read_by_parts(file, outer, seen)
            }
            AstKind::UnaryExpression(unary) => {
                matches!(
                    unary.operator,
                    UnaryOperator::LogicalNot | UnaryOperator::Typeof
                )
            }
            AstKind::BinaryExpression(binary) => {
                use BinaryOperator::{Equality, Inequality, StrictEquality, StrictInequality};
                matches!(
                    binary.operator,
                    Equality | Inequality | StrictEquality | StrictInequality
                ) && (is_nothing(&binary.left) || is_nothing(&binary.right))
            }
            AstKind::LogicalExpression(logical) => {
                logical.operator == LogicalOperator::And && logical.left.span() == own
                    || self.is_read_by_parts(file, outer, seen)
            }
            AstKind::ConditionalExpression(conditional) => {
                conditional.test.span() == own || self.is_read_by_parts(file, outer, seen)
            }
            AstKind::DoWhileStatement(_)
            | AstKind::ExpressionStatement(_)
            | AstKind::ForStatement(_)
            | AstKind::IfStatement(_)
            | AstKind::WhileStatement(_) => true,
            AstKind::ArrowFunctionExpression(_) => {
                self.are_results_read_by_parts(file, outer, seen)
            }
            AstKind::ReturnStatement(_) => self
                .function_around(file, outer)
                .is_some_and(|function| self.are_results_read_by_parts(file, function, seen)),
            AstKind::VariableDeclarator(declarator) => match &declarator.id {
                BindingPattern::BindingIdentifier(name) => {
                    self.are_uses_read_by_parts(file, name.symbol_id(), seen)
                }
                BindingPattern::ObjectPattern(pattern) => {
                    pattern.rest.is_none()
                        && pattern.properties.iter().all(|own| {
                            matches!(&own.key, PropertyKey::StaticIdentifier(key)
                                if !UNREAD.contains(&&*key.name))
                        })
                }
                _ => false,
            },
            AstKind::AssignmentExpression(assignment) => {
                let AssignmentTarget::AssignmentTargetIdentifier(name) = &assignment.left else {
                    return false;
                };
                let scoping = self.files[file].semantic.scoping();
                let symbol = scoping.get_reference(name.reference_id()).symbol_id();
                assignment.right.span() == own
                    && matches!(nodes.parent_kind(outer), AstKind::ExpressionStatement(_))
                    && symbol.is_some_and(|own| self.are_uses_read_by_parts(file, own, seen))
            }
            AstKind::CallExpression(call) => {
                let is_first = call
                    .arguments
                    .first()
                    .is_some_and(|first| first.span() == own);
                if matches!(part(&call.callee), Some(Part::Static(callee))
                    if callee.property.name == "captureException")
                {
                    return is_first;
                }
                if let Expression::Identifier(callee) = call.callee.get_inner_expression() {
                    let scoping = self.files[file].semantic.scoping();
                    let symbol = scoping.get_reference(callee.reference_id()).symbol_id();
                    if symbol.is_none() && callee.name == "Boolean" {
                        return is_first;
                    }
                }
                self.parameter_given(file, call, own)
                    .is_some_and(|(from, own)| self.are_uses_read_by_parts(from, own, seen))
            }
            _ => false,
        }
    }

    fn parameter_given(
        &self,
        file: FileId,
        call: &CallExpression<'a>,
        given: Span,
    ) -> Option<(FileId, SymbolId)> {
        let mut arguments = call.arguments.iter();
        let at = arguments.position(|argument| argument.span() == given)?;
        let Expression::Identifier(callee) = call.callee.get_inner_expression() else {
            return None;
        };
        let scoping = self.files[file].semantic.scoping();
        let symbol = scoping.get_reference(callee.reference_id()).symbol_id()?;
        let Resolved::Local(from, symbol) = self.resolve(file, symbol) else {
            return None;
        };
        let source = function_of(self, from, symbol)?;
        let parameter = source.parameters.items.get(at)?;
        let name = parameter.pattern.get_binding_identifier()?;
        Some((from, name.symbol_id()))
    }

    pub fn is_only_logged(&self, file: FileId, symbol: SymbolId, depth: usize) -> bool {
        let references = self.files[file].semantic.symbol_references(symbol);
        let mut references = references.filter(|own| !own.is_type()).peekable();
        depth < MAX_DEPTH
            && references.peek().is_some()
            && references.all(|own| own.is_read() && self.is_logged(file, own.node_id(), depth))
    }

    fn is_logged(&self, file: FileId, node: NodeId, depth: usize) -> bool {
        let nodes = self.files[file].semantic.nodes();
        let (node, outer) = self.around(file, node);
        let own = nodes.kind(node).span();
        match nodes.kind(outer) {
            AstKind::ObjectExpression(_) | AstKind::SpreadElement(_) => {
                self.is_logged(file, outer, depth)
            }
            AstKind::ObjectProperty(property) => {
                property.value.span() == own && self.is_logged(file, outer, depth)
            }
            AstKind::CallExpression(call) if call.callee.span() != own => {
                let logger = match part(&call.callee) {
                    Some(Part::Static(callee)) => Some(&callee.object),
                    Some(Part::Computed(callee)) => Some(&callee.object),
                    _ => None,
                };
                logger.is_some_and(is_logger)
                    || self
                        .parameter_given(file, call, own)
                        .is_some_and(|(file, own)| self.is_only_logged(file, own, depth + 1))
            }
            _ => false,
        }
    }

    fn function_around(&self, file: FileId, node: NodeId) -> Option<NodeId> {
        let nodes = self.files[file].semantic.nodes();
        nodes.ancestor_ids(node).find(|own| {
            matches!(
                nodes.kind(*own),
                AstKind::ArrowFunctionExpression(_) | AstKind::Function(_)
            )
        })
    }

    fn are_results_read_by_parts(&self, file: FileId, function: NodeId, seen: &mut Seen) -> bool {
        let nodes = self.files[file].semantic.nodes();
        let name = match nodes.kind(function) {
            AstKind::Function(own) if own.id.is_some() => own.id.as_ref(),
            _ => match nodes.kind(self.around(file, function).1) {
                AstKind::VariableDeclarator(own) => match &own.id {
                    BindingPattern::BindingIdentifier(name) => Some(&**name),
                    _ => None,
                },
                _ => None,
            },
        };
        let Some(symbol) = name.map(|own| own.symbol_id()) else {
            return false;
        };
        if seen.contains(&(file, symbol)) {
            return true;
        }
        seen.push((file, symbol));
        let place = Resolved::Local(file, symbol);
        self.files.iter().enumerate().all(|(id, other)| {
            let own = (id == file).then_some(symbol);
            let imported = other.imports.keys().copied();
            let imported = imported.filter(|own| self.resolve(id, *own) == place);
            own.into_iter().chain(imported).all(|name| {
                let nodes = other.semantic.nodes();
                other.semantic.symbol_references(name).all(|reference| {
                    if !reference.is_read() || reference.is_type() {
                        return true;
                    }
                    let (node, outer) = self.around(id, reference.node_id());
                    match nodes.kind(outer) {
                        AstKind::CallExpression(call)
                            if call.callee.span() == nodes.kind(node).span() =>
                        {
                            self.is_read_by_parts(id, outer, seen)
                        }
                        AstKind::ExportSpecifier(_) => true,
                        _ => false,
                    }
                })
            })
        })
    }

    fn are_uses_read_by_parts(&self, file: FileId, symbol: SymbolId, seen: &mut Seen) -> bool {
        if seen.contains(&(file, symbol)) {
            return true;
        }
        seen.push((file, symbol));
        let mut references = self.files[file].semantic.symbol_references(symbol);
        references.all(|reference| {
            !reference.is_read() || self.is_read_by_parts(file, reference.node_id(), seen)
        })
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn value_for(
        &mut self,
        (file, pattern): (FileId, Option<&BindingPattern<'a>>),
        argument: &Expression<'a>,
    ) -> Result<Term> {
        let is_object = matches!(
            argument.get_inner_expression(),
            Expression::ObjectExpression(_)
        );
        let name = pattern.and_then(BindingPattern::get_binding_identifier);
        let is_logged = is_object
            && name.is_some_and(|own| self.project.is_only_logged(file, own.symbol_id(), 0));
        match is_logged {
            true => self.poured(Some(Sink::Log), |own| own.value(argument)),
            false => self.value(argument),
        }
    }

    pub fn viewed(&self, mut term: Term, expression: &Expression<'a>) -> Term {
        if !matches!(term.kind, Kind::Error | Kind::Failure) {
            return term;
        }
        let node = match expression.get_inner_expression() {
            Expression::Identifier(own) => Some(own.node_id()),
            Expression::StaticMemberExpression(own) => Some(own.node_id()),
            _ => None,
        };
        let is_viewed = node.is_some_and(|own| {
            self.sink.is_none()
                && self
                    .project
                    .is_read_by_parts(self.file, own, &mut Vec::new())
        });
        term.known = is_viewed.into();
        term
    }
}
