use oxc::{
    ast::{
        AstKind,
        ast::{
            AssignmentTarget, BindingPattern, CallExpression, Expression, ForStatementLeft,
            LogicalOperator,
        },
    },
    semantic::{NodeId, SymbolId},
    span::GetSpan,
};

use super::{Part, Result, Translator, part, stop};
use crate::json;

const ITEM_METHODS: &[&str] = &["at", "find", "findLast", "get", "pop", "shift"];
const VISITING_METHODS: &[&str] = &["every", "filter", "flatMap", "forEach", "map", "some"];
const MAX_STEPS: usize = 6;

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Any,
    Key(String),
}

struct Kept {
    path: Vec<Step>,
    store: NodeId,
    name: SymbolId,
}

fn step(key: Option<String>) -> Step {
    key.map_or(Step::Any, Step::Key)
}

fn literal_key(key: &Expression<'_>) -> Option<String> {
    match key.get_inner_expression() {
        Expression::StringLiteral(key) => Some(key.value.as_str()?.into()),
        Expression::NumericLiteral(key) => Some(key.value.to_string()),
        _ => None,
    }
}

fn is_inside(kept: &[Step], changed: &[Step]) -> bool {
    kept.len() < changed.len()
        && kept
            .iter()
            .zip(changed)
            .all(|(one, two)| one == two || *one == Step::Any || *two == Step::Any)
}

impl<'a> Translator<'_, 'a> {
    pub fn is_unshared(&self, expression: &Expression<'a>, keys: &[String]) -> Result<()> {
        let Some((root, name, mut path)) = self.read_from(expression, 0) else {
            return Ok(());
        };
        let is_known = |key: &String| key.starts_with('"') && key.ends_with('"');
        path.extend(
            keys.iter()
                .map(|key| step(is_known(key).then(|| key.trim_matches('"').into()))),
        );
        if keys.is_empty() {
            path.push(Step::Any);
        }
        if path.len() < 2 {
            return Ok(());
        }
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let mut kept = Vec::new();
        self.items_kept(root, &[], 0, &mut kept);
        let at = expression.span();
        let declared = nodes
            .kind(semantic.scoping().symbol_declaration(root))
            .span();
        let is_shared = kept.iter().any(|own| {
            let store = nodes.kind(own.store).span();
            is_inside(&own.path, &path)
                && !self.is_put_back(own, root)
                && (store.end <= at.start
                    || own.name != name
                        && nodes.ancestor_ids(own.store).any(|id| {
                            let own = nodes.kind(id);
                            let span = own.span();
                            is_loop(own)
                                && span.start <= at.start
                                && at.end <= span.end
                                && !(span.start <= declared.start && declared.end <= span.end)
                        }))
        });
        match is_shared {
            true => stop("changes a value that is also kept elsewhere"),
            false => Ok(()),
        }
    }

    fn is_put_back(&self, kept: &Kept, root: SymbolId) -> bool {
        let nodes = self.project.files[self.file].semantic.nodes();
        let place = match nodes.kind(kept.store) {
            AstKind::AssignmentExpression(assignment) => match &assignment.left {
                AssignmentTarget::StaticMemberExpression(member) => &member.object,
                AssignmentTarget::ComputedMemberExpression(member) => &member.object,
                _ => return false,
            },
            AstKind::CallExpression(call) => match part(&call.callee) {
                Some(Part::Static(callee)) if callee.property.name == "set" => &callee.object,
                _ => return false,
            },
            _ => return false,
        };
        self.read_from(place, 0)
            .is_some_and(|(own, _, path)| own == root && path.len() + 1 == kept.path.len())
    }

    fn read_from(
        &self,
        expression: &Expression<'a>,
        steps: usize,
    ) -> Option<(SymbolId, SymbolId, Vec<Step>)> {
        if steps > MAX_STEPS {
            return None;
        }
        let deeper = |object: &Expression<'a>, key: Option<String>| {
            let (root, name, mut path) = self.read_from(object, steps + 1)?;
            path.push(step(key));
            Some((root, name, path))
        };
        match (expression.get_inner_expression(), part(expression)) {
            (Expression::Identifier(name), _) => {
                let symbol = self.symbol(name)?;
                let (root, _, path) =
                    self.origin_of(symbol, steps + 1)
                        .unwrap_or((symbol, symbol, Vec::new()));
                Some((root, symbol, path))
            }
            (Expression::LogicalExpression(logical), _)
                if logical.operator != LogicalOperator::And =>
            {
                self.read_from(&logical.left, steps + 1)
            }
            (_, Some(Part::Static(member))) => {
                deeper(&member.object, Some(member.property.name.to_string()))
            }
            (_, Some(Part::Computed(member))) => {
                deeper(&member.object, literal_key(&member.expression))
            }
            (_, Some(Part::Call(call))) => match part(&call.callee) {
                Some(Part::Static(callee))
                    if ITEM_METHODS.contains(&callee.property.name.as_str()) =>
                {
                    deeper(&callee.object, None)
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn origin_of(&self, symbol: SymbolId, steps: usize) -> Option<(SymbolId, SymbolId, Vec<Step>)> {
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        let node = semantic.scoping().symbol_declaration(symbol);
        let is_own = |pattern: &BindingPattern<'a>| matches!(pattern, BindingPattern::BindingIdentifier(own) if own.symbol_id() == symbol);
        match nodes.kind(node) {
            AstKind::VariableDeclarator(own) if is_own(&own.id) => match &own.init {
                Some(init) => self
                    .read_from(init, steps)
                    .filter(|(.., path)| !path.is_empty()),
                None => {
                    let outer = nodes.parent_id(nodes.parent_id(node));
                    let AstKind::ForOfStatement(own) = nodes.kind(outer) else {
                        return None;
                    };
                    let (root, name, mut path) = self.read_from(&own.right, steps)?;
                    path.push(Step::Any);
                    Some((root, name, path))
                }
            },
            AstKind::FormalParameter(own) if is_own(&own.pattern) => {
                let function = nodes.parent_id(nodes.parent_id(node));
                let AstKind::CallExpression(call) = nodes.parent_kind(function) else {
                    return None;
                };
                let first = call.arguments.first()?;
                let is_first = first.span() == nodes.kind(function).span()
                    && matches!(nodes.parent_kind(node), AstKind::FormalParameters(all)
                        if all.items.first().is_some_and(|first| first.span == own.span));
                let (root, name, mut path) = self.read_from(visited(call)?, steps)?;
                path.push(Step::Any);
                is_first.then_some((root, name, path))
            }
            _ => None,
        }
    }

    fn items_kept(&self, symbol: SymbolId, base: &[Step], steps: usize, kept: &mut Vec<Kept>) {
        if steps > MAX_STEPS {
            return;
        }
        let semantic = &self.project.files[self.file].semantic;
        let nodes = semantic.nodes();
        for reference in semantic.symbol_references(symbol) {
            let mut node = reference.node_id();
            let mut path = base.to_vec();
            loop {
                let parent = nodes.parent_id(node);
                let own = nodes.kind(node).span();
                match nodes.kind(parent) {
                    AstKind::ParenthesizedExpression(_)
                    | AstKind::TSAsExpression(_)
                    | AstKind::TSNonNullExpression(_)
                    | AstKind::ChainExpression(_) => {}
                    AstKind::LogicalExpression(logical)
                        if logical.operator != LogicalOperator::And => {}
                    AstKind::StaticMemberExpression(member) => {
                        let name = member.property.name.as_str();
                        let outer = nodes.parent_id(parent);
                        match nodes.kind(outer) {
                            AstKind::CallExpression(call) if call.callee.span() == member.span => {
                                if VISITING_METHODS.contains(&name) {
                                    self.kept_in_visitor(call, &path, steps, kept);
                                }
                                if !ITEM_METHODS.contains(&name) {
                                    break;
                                }
                                path.push(Step::Any);
                                node = outer;
                                continue;
                            }
                            _ => path.push(Step::Key(name.into())),
                        }
                    }
                    AstKind::ComputedMemberExpression(member) if member.object.span() == own => {
                        path.push(step(literal_key(&member.expression)));
                    }
                    AstKind::VariableDeclarator(declarator) => {
                        self.kept_by(&declarator.id, &path, steps, kept);
                        break;
                    }
                    AstKind::ForOfStatement(statement) if statement.right.span() == own => {
                        if let ForStatementLeft::VariableDeclaration(own) = &statement.left {
                            path.push(Step::Any);
                            for own in &own.declarations {
                                self.kept_by(&own.id, &path, steps, kept);
                            }
                        }
                        break;
                    }
                    _ => {
                        if let Some(store) = self.store_of(node)
                            && !path.is_empty()
                        {
                            kept.push(Kept {
                                path,
                                store,
                                name: symbol,
                            });
                        }
                        break;
                    }
                }
                node = parent;
            }
        }
    }

    fn kept_in_visitor(
        &self,
        call: &CallExpression<'a>,
        path: &[Step],
        steps: usize,
        kept: &mut Vec<Kept>,
    ) {
        let first = call.arguments.first().and_then(|own| own.as_expression());
        if let Some(source) = first.and_then(|own| self.function_at(own))
            && let Some(item) = source.parameters.items.first()
        {
            let path = [path, &[Step::Any]].concat();
            self.kept_by(&item.pattern, &path, steps, kept);
        }
    }

    fn kept_by(
        &self,
        pattern: &BindingPattern<'a>,
        path: &[Step],
        steps: usize,
        kept: &mut Vec<Kept>,
    ) {
        match pattern {
            BindingPattern::BindingIdentifier(name) => {
                self.items_kept(name.symbol_id(), path, steps + 1, kept);
            }
            BindingPattern::ObjectPattern(pattern) => {
                for own in &pattern.properties {
                    let path = [path, &[step(json::key(&own.key))]].concat();
                    self.kept_by(&own.value, &path, steps, kept);
                }
            }
            _ => {}
        }
    }
}

fn visited<'e, 'a>(call: &'e CallExpression<'a>) -> Option<&'e Expression<'a>> {
    match part(&call.callee) {
        Some(Part::Static(callee)) if VISITING_METHODS.contains(&callee.property.name.as_str()) => {
            Some(&callee.object)
        }
        _ => None,
    }
}

pub fn is_loop(node: AstKind<'_>) -> bool {
    matches!(
        node,
        AstKind::ArrowFunctionExpression(_)
            | AstKind::DoWhileStatement(_)
            | AstKind::ForInStatement(_)
            | AstKind::ForOfStatement(_)
            | AstKind::ForStatement(_)
            | AstKind::Function(_)
            | AstKind::WhileStatement(_)
    )
}
