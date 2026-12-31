use oxc::{
    ast::{
        AstKind,
        ast::{AssignmentTarget, BindingPattern, Expression, PropertyKey},
    },
    semantic::{NodeId, SymbolId},
    span::GetSpan,
    syntax::operator::{BinaryOperator, LogicalOperator, UnaryOperator},
};

use super::{Kind, Part, Term, Translator, functions::function_of, part};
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
                let mut arguments = call.arguments.iter();
                let Some(at) = arguments.position(|argument| argument.span() == own) else {
                    return false;
                };
                if matches!(part(&call.callee), Some(Part::Static(callee))
                    if callee.property.name == "captureException")
                {
                    return at == 0;
                }
                let Expression::Identifier(callee) = call.callee.get_inner_expression() else {
                    return false;
                };
                let scoping = self.files[file].semantic.scoping();
                let symbol = scoping.get_reference(callee.reference_id()).symbol_id();
                if symbol.is_none() && callee.name == "Boolean" {
                    return true;
                }
                let Some(Resolved::Local(from, symbol)) = symbol.map(|own| self.resolve(file, own))
                else {
                    return false;
                };
                let Some(source) = function_of(self, from, symbol) else {
                    return false;
                };
                let parameter = source.parameters.items.get(at);
                parameter
                    .and_then(|own| own.pattern.get_binding_identifier())
                    .is_some_and(|own| self.are_uses_read_by_parts(from, own.symbol_id(), seen))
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
