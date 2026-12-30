use oxc::{
    ast::{
        AstKind,
        ast::{
            ArrayExpressionElement, AssignmentOperator, AssignmentTarget, BindingPattern,
            Expression, LogicalOperator, ObjectPropertyKind,
        },
    },
    semantic::{NodeId, SymbolId},
    span::GetSpan,
};

use super::{
    Kind, Local, Part, Result, Term, Translator,
    changes::{Target, is_storing},
    mentions, part, stop,
};
use crate::{json, rust::quote};

pub const STORED: &str = "changes a value after it was stored";
const MOVING_METHODS: &[&str] = &["pop", "reverse", "shift", "sort", "splice", "unshift"];

#[derive(Clone)]
pub struct Moved {
    symbol: SymbolId,
    name: String,
    path: Vec<String>,
}

impl<'a> Translator<'_, 'a> {
    pub fn store_of(&self, node: NodeId) -> Option<NodeId> {
        let nodes = self.project.files[self.file].semantic.nodes();
        let own = nodes.kind(node).span();
        let mut node = node;
        loop {
            let parent = nodes.parent_id(node);
            let inner = nodes.kind(node).span();
            match nodes.kind(parent) {
                AstKind::ConditionalExpression(own) if own.test.span() == inner => return None,
                AstKind::LogicalExpression(own)
                    if own.operator == LogicalOperator::And && own.left.span() == inner =>
                {
                    return None;
                }
                AstKind::ObjectProperty(_)
                | AstKind::ObjectExpression(_)
                | AstKind::ArrayExpression(_)
                | AstKind::ConditionalExpression(_)
                | AstKind::LogicalExpression(_)
                | AstKind::TSAsExpression(_)
                | AstKind::ParenthesizedExpression(_) => node = parent,
                AstKind::AssignmentExpression(assignment) => {
                    let is_value = assignment.right.span().start <= own.start;
                    return is_value.then_some(parent);
                }
                AstKind::VariableDeclarator(_) => return Some(parent),
                AstKind::CallExpression(call) => {
                    let is_store = matches!(part(&call.callee), Some(Part::Static(callee))
                        if is_storing(callee.property.name.as_str()))
                        && call.callee.span().end <= own.start;
                    return is_store.then_some(parent);
                }
                _ => return None,
            }
        }
    }

    pub fn is_moved(&self, symbol: SymbolId) -> bool {
        let mut moved = self.moved.values().flatten();
        moved.any(|own| own.symbol == symbol)
    }

    pub fn moves(&mut self, symbol: SymbolId, changes: &[u32]) -> bool {
        let Some((at, moved)) = self.moved_at(symbol, changes) else {
            return false;
        };
        self.moved.entry(at).or_default().push(moved);
        true
    }

    fn moved_at(&self, symbol: SymbolId, changes: &[u32]) -> Option<(u32, Moved)> {
        let file = &self.project.files[self.file];
        let semantic = &file.semantic;
        let nodes = semantic.nodes();
        let last_change = *changes.iter().max()?;
        let mut stores = semantic.symbol_references(symbol).filter_map(|reference| {
            let node = reference.node_id();
            let store = self.store_of(node)?;
            (nodes.kind(node).span().start < last_change).then_some((node, store))
        });
        let (node, store) = stores.next()?;
        if stores.next().is_some() {
            return None;
        }
        let block = |node: NodeId| {
            let mut ancestors = nodes.ancestor_ids(node);
            ancestors.find(|id| {
                matches!(
                    nodes.kind(*id),
                    AstKind::BlockStatement(_) | AstKind::FunctionBody(_)
                )
            })
        };
        let declared = semantic.scoping().symbol_declaration(symbol);
        let statement = nodes.parent_id(store);
        let is_statement = match nodes.kind(statement) {
            AstKind::ExpressionStatement(_) => true,
            AstKind::VariableDeclaration(own) => own.declarations.len() == 1,
            _ => false,
        };
        let is_beside = nodes.parent_id(nodes.parent_id(declared)) == nodes.parent_id(statement);
        if !is_statement || !is_beside || block(declared) != block(store) {
            return None;
        }
        let own = nodes.kind(node).span();
        let text = |node: &dyn GetSpan| node.span().source_text(file.source).replace("?.", ".");
        let uses = semantic.symbol_references(symbol);
        let last = uses.map(|own| semantic.reference_span(own).end).max()?;
        let after = |start: u32| &file.source[start as usize..last.max(start) as usize];
        let (value, owner) = match nodes.kind(store) {
            AstKind::AssignmentExpression(assignment) => {
                let is_member = matches!(
                    assignment.left,
                    AssignmentTarget::ComputedMemberExpression(_)
                        | AssignmentTarget::StaticMemberExpression(_)
                );
                if !is_member || assignment.operator != AssignmentOperator::Assign {
                    return None;
                }
                (&assignment.right, text(&assignment.left))
            }
            AstKind::VariableDeclarator(declarator) => {
                let BindingPattern::BindingIdentifier(name) = &declarator.id else {
                    return None;
                };
                (declarator.init.as_ref()?, name.name.to_string())
            }
            AstKind::CallExpression(call) => {
                let Some(Part::Static(callee)) = part(&call.callee) else {
                    return None;
                };
                let method = callee.property.name.as_str();
                let value = match (method, call.arguments.as_slice()) {
                    ("push", [value]) | ("set", [_, value]) => value.as_expression()?,
                    _ => return None,
                };
                (value, text(&callee.object))
            }
            _ => return None,
        };
        let path = path_to(value, own.start)?;
        if matches!(nodes.kind(store), AstKind::VariableDeclarator(_)) && path.is_empty() {
            return None;
        }
        let rest = after(nodes.kind(store).span().end).replace("?.", ".");
        let mut root = owner.as_str();
        let mut is_kept = true;
        loop {
            is_kept &= !has_place(&rest, &format!("{root} = "))
                && !rest.contains(&format!("delete {root}"));
            match root.rfind(['.', '[']) {
                Some(end) => root = &root[..end],
                None => break,
            }
        }
        let list = owner.as_str();
        let has_entries = ["clear", "delete", "set"]
            .iter()
            .any(|method| has_place(&rest, &format!("{list}.{method}(")));
        if !is_kept || has_entries || changes_order(&rest, list) {
            return None;
        }
        let moved = Moved {
            symbol,
            name: semantic.scoping().symbol_name(symbol).to_string(),
            path,
        };
        Some((nodes.kind(statement).span().start, moved))
    }

    pub fn before_store(
        &mut self,
        statement: &Expression<'a>,
        moved: &[Moved],
    ) -> Result<(Option<String>, Vec<Target>)> {
        let mut targets = Vec::new();
        let mut line = None;
        let target = match (statement.get_inner_expression(), part(statement)) {
            (Expression::AssignmentExpression(assignment), _) => match &assignment.left {
                AssignmentTarget::StaticMemberExpression(member) => {
                    self.target_of(&member.object, vec![quote(member.property.name.as_str())])?
                }
                AssignmentTarget::ComputedMemberExpression(member) => {
                    let key = self.key(&member.expression)?;
                    self.target_of(&member.object, vec![key])?
                }
                _ => return stop(STORED),
            },
            (_, Some(Part::Call(call))) => {
                let Some(Part::Static(callee)) = part(&call.callee) else {
                    return stop(STORED);
                };
                if callee.property.name == "set" {
                    match self.entry_of(callee, call)? {
                        Some(entry) => Target::Entry(entry, Vec::new()),
                        None => return stop(STORED),
                    }
                } else {
                    let list = self.target_of(&callee.object, Vec::new())?;
                    let at = self.name(&format!("{}At", moved[0].name));
                    let place = self.place_of(&list);
                    line = Some(format!("let {at} = {place}.length().unwrap_or_default();"));
                    list.deeper(vec![format!("&{at}.to_string()")])
                }
            }
            _ => return stop(STORED),
        };
        let is_lasting = |key: &String| !self.variables.iter().any(|name| mentions(key, name));
        if !target.keys().iter().all(is_lasting) {
            return stop(STORED);
        }
        for own in moved {
            targets.push(target.clone().deeper(own.path.clone()));
        }
        Ok((line, targets))
    }

    pub fn declared_store(
        &mut self,
        pattern: &BindingPattern<'a>,
        moved: Vec<Moved>,
    ) -> Result<()> {
        let BindingPattern::BindingIdentifier(name) = pattern else {
            return stop(STORED);
        };
        let place = match self.locals.get(&name.symbol_id()) {
            Some(Local::Term(term))
                if term.is_place && matches!(term.kind, Kind::Document | Kind::Owned) =>
            {
                term.clone()
            }
            _ => return stop(STORED),
        };
        let targets = moved
            .iter()
            .map(|own| Target::Property(place.clone(), own.path.clone()));
        let targets = targets.collect();
        self.after_store(moved, targets);
        Ok(())
    }

    pub fn after_store(&mut self, moved: Vec<Moved>, targets: Vec<Target>) {
        for (own, target) in moved.into_iter().zip(targets) {
            let place = Term::place(self.place_of(&target), Kind::Json);
            self.locals.insert(own.symbol, Local::Term(place));
            self.aliases.insert(own.symbol, target);
        }
    }
}

pub fn changes_order(text: &str, list: &str) -> bool {
    let mut methods = MOVING_METHODS.iter();
    methods.any(|method| has_place(text, &format!("{list}.{method}(")))
        || has_place(text, &format!("{list}.length = "))
        || has_place(text, &format!("{list} = "))
}

pub fn has_place(text: &str, place: &str) -> bool {
    text.match_indices(place).any(|(at, _)| {
        let before = &text[..at];
        let is_inside = |own: char| own.is_alphanumeric() || matches!(own, '$' | '.' | '_');
        before.ends_with("...") || !before.ends_with(is_inside)
    })
}

fn path_to(value: &Expression<'_>, at: u32) -> Option<Vec<String>> {
    let value = value.get_inner_expression();
    if !(value.span().start..value.span().end).contains(&at) {
        return None;
    }
    let (key, value) = match value {
        Expression::Identifier(_) => return Some(Vec::new()),
        Expression::ObjectExpression(object) => {
            let mut properties = object.properties.iter();
            let (key, value) = properties.find_map(|property| match property {
                ObjectPropertyKind::ObjectProperty(own) if own.value.span().start <= at => {
                    let is_here = at < own.value.span().end;
                    is_here.then(|| Some((json::key(&own.key)?, &own.value)))
                }
                _ => None,
            })??;
            if properties.any(|own| !matches!(own, ObjectPropertyKind::ObjectProperty(_))) {
                return None;
            }
            (key, value)
        }
        Expression::ArrayExpression(array) => {
            let mut elements = array.elements.iter().enumerate();
            elements.find_map(|(index, element)| match element {
                ArrayExpressionElement::SpreadElement(_) => Some(None),
                element => {
                    let element = element.as_expression()?;
                    let span = element.span();
                    let is_here = (span.start..span.end).contains(&at);
                    is_here.then(|| Some((index.to_string(), element)))
                }
            })??
        }
        _ => return None,
    };
    let mut path = vec![quote(&key)];
    path.extend(path_to(value, at)?);
    Some(path)
}
