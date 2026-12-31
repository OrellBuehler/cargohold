use std::collections::HashMap;

use oxc::{
    ast::{
        AstKind,
        ast::{
            Argument, ArrayExpressionElement, AssignmentExpression, AssignmentOperator,
            AssignmentTarget, BindingPattern, CallExpression, Expression, LogicalOperator,
            ObjectPropertyKind,
        },
    },
    semantic::{NodeId, SymbolId},
    span::GetSpan,
    syntax::operator::{BinaryOperator, UnaryOperator},
};

use super::{
    INFINITY, Kind, Part, Result, Source, Term, Translator,
    copies::{
        At, COPYING, Copies, FINDING, SORTING, Search, VISITING, after, argument, path_to,
        starts_like,
    },
    part,
    shares::{Step, literal_key, step},
    source_of,
    statements::all_elements,
    stop,
    values::bare,
};
use crate::{
    json,
    project::{FileId, Resolved},
};

const COUNTING: &[&str] = &[
    "findIndex",
    "findLastIndex",
    "indexOf",
    "lastIndexOf",
    "localeCompare",
    "push",
    "search",
    "unshift",
];

const MAX_DEPTH: usize = 20;

pub type Counts = HashMap<(FileId, NodeId, bool), Count>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Count {
    Certain,
    Endless,
    Missing,
    Mixed,
    Nothing,
    Null,
    Other,
    Uncertain,
}

impl Count {
    fn is_number(self) -> bool {
        matches!(self, Self::Certain | Self::Uncertain)
    }

    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Self::Missing, _) | (_, Self::Missing) => Self::Missing,
            (Self::Endless, _) | (_, Self::Endless) => Self::Endless,
            (Self::Nothing, own) | (own, Self::Nothing) => own,
            (own, other) if own == other => own,
            (Self::Certain | Self::Uncertain, Self::Certain | Self::Uncertain) => Self::Uncertain,
            (Self::Mixed, Self::Certain | Self::Uncertain | Self::Null)
            | (Self::Certain | Self::Uncertain | Self::Null, Self::Mixed)
            | (Self::Null, Self::Uncertain)
            | (Self::Uncertain, Self::Null) => Self::Mixed,
            _ => Self::Other,
        }
    }

    fn any(all: impl IntoIterator<Item = Self>) -> Self {
        all.into_iter().fold(Self::Nothing, Self::or)
    }

    fn converted(self) -> Self {
        match self {
            Self::Certain => self,
            _ => Self::Uncertain,
        }
    }

    fn unless_failed(self) -> Self {
        match self {
            Self::Uncertain => Self::Certain,
            own => own,
        }
    }

    fn after(self, operator: BinaryOperator, other: Self) -> Self {
        let is_certain = self == Self::Certain && other == Self::Certain;
        match operator {
            BinaryOperator::Addition => match (self, other) {
                (Self::Nothing, own) | (own, Self::Nothing) => own,
                _ if self.is_number() && other.is_number() => self.or(other),
                _ => Self::Other,
            },
            BinaryOperator::Division | BinaryOperator::Remainder => Self::Uncertain,
            own if own.is_bitwise() || own.is_arithmetic() && is_certain => Self::Certain,
            own if own.is_arithmetic() => Self::Uncertain,
            _ => Self::Other,
        }
    }
}

struct Endless {
    is_negative: bool,
    others: Count,
}

pub fn is_endless(code: &str) -> bool {
    bare(code).trim_start_matches('-') == INFINITY
}

fn is_global(copies: &Copies<'_, '_, '_>, expression: &Expression<'_>, name: &str) -> bool {
    matches!(expression.get_inner_expression(), Expression::Identifier(own)
        if own.name == name && copies.is_unknown(own))
}

impl<'t, 'a> Copies<'_, 't, 'a> {
    pub fn count(&self, value: &Expression<'a>, path: &[Step], at: At) -> Count {
        if !self.search.can_go_on() {
            return Count::Other;
        }
        match part(value) {
            Some(Part::Static(member)) => {
                let key = member.property.name.as_str();
                return match (&member.object, key) {
                    (_, "length") if path.is_empty() => Count::Certain,
                    (own, "NEGATIVE_INFINITY" | "POSITIVE_INFINITY")
                        if is_global(self, own, "Number") =>
                    {
                        Count::Endless
                    }
                    (own, _) if is_global(self, own, "Number") || is_global(self, own, "Math") => {
                        Count::Certain
                    }
                    (own, _) => self.count(own, &after(step(Some(key.into())), path), at),
                };
            }
            Some(Part::Computed(member)) => {
                let key = step(literal_key(&member.expression));
                return self.count(&member.object, &after(key, path), at);
            }
            Some(Part::Call(call)) => return self.count_in_call(call, path, at),
            None => {}
        }
        match value.get_inner_expression() {
            Expression::NumericLiteral(_) => Count::Certain,
            Expression::NullLiteral(_) => Count::Null,
            Expression::Identifier(name) => match self.symbol(value) {
                Some(symbol) => self.count_at(symbol, path, at),
                None => match name.name.as_str() {
                    "Infinity" => Count::Endless,
                    "NaN" => Count::Uncertain,
                    "undefined" => Count::Nothing,
                    _ => Count::Other,
                },
            },
            Expression::UnaryExpression(own) => match own.operator {
                UnaryOperator::UnaryNegation | UnaryOperator::UnaryPlus => {
                    self.count(&own.argument, path, at).converted()
                }
                UnaryOperator::BitwiseNot => Count::Certain,
                UnaryOperator::Void => Count::Nothing,
                _ => Count::Other,
            },
            Expression::BinaryExpression(own) => {
                let sides = [&own.left, &own.right].map(|own| self.count(own, path, at));
                sides[0].after(own.operator, sides[1])
            }
            Expression::LogicalExpression(own)
                if self.search.finds_gaps && own.operator != LogicalOperator::And =>
            {
                self.count(&own.right, path, at)
            }
            Expression::LogicalExpression(own) => {
                let left = self.count(&own.left, path, at);
                let left = match own.operator {
                    LogicalOperator::Or => left.unless_failed(),
                    _ => left,
                };
                left.or(self.count(&own.right, path, at))
            }
            Expression::ConditionalExpression(own) => {
                Count::any([&own.consequent, &own.alternate].map(|own| self.count(own, path, at)))
            }
            Expression::AwaitExpression(own) => self.count(&own.argument, path, at),
            Expression::AssignmentExpression(own) if own.operator == AssignmentOperator::Assign => {
                self.count(&own.right, path, at)
            }
            Expression::ObjectExpression(object) => {
                let Some((first, path)) = path.split_first() else {
                    return Count::Other;
                };
                let mut found = Count::Nothing;
                for property in object.properties.iter().rev() {
                    match property {
                        ObjectPropertyKind::SpreadProperty(own) => {
                            let path = after(first.clone(), path);
                            found = found.or(self.count(&own.argument, &path, at));
                        }
                        ObjectPropertyKind::ObjectProperty(own) => {
                            let key = step(json::key(&own.key));
                            if key == *first && key != Step::Any {
                                return found.or(self.count(&own.value, path, at));
                            }
                            if key == Step::Any || *first == Step::Any {
                                found = found.or(self.count(&own.value, path, at));
                            }
                        }
                        ObjectPropertyKind::MethodProperty(_) => {}
                    }
                }
                found
            }
            Expression::ArrayExpression(array) if !path.is_empty() => {
                let place = match &path[0] {
                    Step::Key(key) => key.parse().ok(),
                    Step::Any => None,
                };
                let place = place.filter(|at: &usize| {
                    let before = array.elements.iter().take(at + 1);
                    !before.into_iter().any(|own| own.is_spread())
                });
                let elements = array.elements.iter().enumerate();
                let elements = elements.filter(|(at, _)| place.is_none_or(|own| own == *at));
                Count::any(elements.map(|(_, element)| match element {
                    ArrayExpressionElement::SpreadElement(own) => {
                        self.count(&own.argument, &moved(path), at)
                    }
                    own => match own.as_expression() {
                        Some(own) => self.count_kept(own, &path[1..], at),
                        None => Count::Nothing,
                    },
                }))
            }
            Expression::NewExpression(new)
                if !path.is_empty()
                    && new.arguments.is_empty()
                    && ["Map", "Set"]
                        .iter()
                        .any(|own| is_global(self, &new.callee, own)) =>
            {
                Count::Nothing
            }
            _ => Count::Other,
        }
    }

    fn count_kept(&self, value: &Expression<'a>, path: &[Step], at: At) -> Count {
        match self.search.finds_gaps && path.is_empty() && self.can_be_missing(value) {
            true => Count::Missing,
            false => self.count(value, path, at),
        }
    }

    fn count_in_call(&self, call: &CallExpression<'a>, path: &[Step], at: At) -> Count {
        let first = argument(call, 0);
        let given = |own: &Argument<'a>| match own {
            Argument::SpreadElement(own) => self.count(&own.argument, &[Step::Any], at),
            own => own
                .as_expression()
                .map_or(Count::Other, |own| self.count(own, &[], at)),
        };
        let numbers = || Count::any(call.arguments.iter().map(|own| given(own).converted()));
        if let Some((other, source)) = self.called(&call.callee) {
            return other.count_in_returns(&source, path);
        }
        let Some(Part::Static(callee)) = part(&call.callee) else {
            let is_number = path.is_empty()
                && ["Number", "parseFloat", "parseInt"]
                    .iter()
                    .any(|own| is_global(self, &call.callee, own));
            return match (is_number, first) {
                (true, Some(own)) => self.count(own, &[], at).converted(),
                (true, None) => Count::Certain,
                (false, _) => Count::Other,
            };
        };
        let object = &callee.object;
        let method = callee.property.name.as_str();
        let visited = first.filter(|_| !path.is_empty());
        if let Expression::Identifier(name) = object.get_inner_expression()
            && self.symbol(object).is_none()
        {
            return match (name.name.as_str(), method) {
                ("Date", "now") | ("Math", "random") => Count::Certain,
                ("Date", "UTC" | "parse") => Count::Uncertain,
                ("Math", _) => numbers(),
                ("Number", "parseFloat" | "parseInt") => Count::Uncertain,
                ("Array", "from") => match (visited, argument(call, 1)) {
                    (Some(_), Some(visitor)) => self.count_in_visitor(visitor, &path[1..]),
                    (Some(list), None) => self.count(list, path, at),
                    _ => Count::Other,
                },
                ("Promise", "all") if let Some(own) = visited => self.count(own, path, at),
                ("Object", "values") if let Some(own) = visited => self.count(own, path, at),
                _ => Count::Other,
            };
        }
        if FINDING.contains(&method) {
            return self.count(object, &after(Step::Any, path), at);
        }
        match (method, first) {
            ("reduce" | "reduceRight", Some(visitor)) => match self.function_in(visitor) {
                Some((other, source)) => {
                    let start = match argument(call, 1) {
                        Some(start) => self.count(start, path, at),
                        None => self.count(object, &after(Step::Any, path), at),
                    };
                    start.or(other.count_in_returns(&source, path))
                }
                None => Count::Other,
            },
            _ if path.is_empty() => match method {
                own if COUNTING.contains(&own) => Count::Certain,
                "charCodeAt" | "codePointAt" | "getTime" | "valueOf" => Count::Uncertain,
                own if own.starts_with("getUTC") => Count::Uncertain,
                "getDate" | "getDay" | "getFullYear" | "getHours" | "getMinutes" | "getMonth"
                | "getSeconds" => Count::Uncertain,
                _ => Count::Other,
            },
            ("map", Some(visitor)) => {
                let is_gap = self.search.finds_gaps
                    && path.len() == 1
                    && self
                        .function_in(visitor)
                        .is_some_and(|(other, source)| other.can_return_nothing(&source));
                match is_gap {
                    true => Count::Missing,
                    false => self.count_in_visitor(visitor, &path[1..]),
                }
            }
            ("flatMap", Some(visitor)) => self.count_in_visitor(visitor, &moved(path)),
            ("concat", _) => {
                let others = call.arguments.iter().filter_map(Argument::as_expression);
                let path = moved(path);
                let others = others.map(|own| self.count(own, &path, at));
                self.count(object, &path, at).or(Count::any(others))
            }
            ("filter", Some(test)) if self.search.finds_gaps && self.drops_gaps(test) => {
                Count::Nothing
            }
            (own, _) if COPYING.contains(&own) || SORTING.contains(&own) => {
                self.count(object, &moved(path), at)
            }
            _ => Count::Other,
        }
    }

    fn count_in_visitor(&self, visitor: &Expression<'a>, path: &[Step]) -> Count {
        let is_number = |own: &&str| is_global(self, visitor, own);
        match self.function_in(visitor) {
            Some((other, source)) => other.count_in_returns(&source, path),
            None if path.is_empty()
                && ["Number", "parseFloat", "parseInt"].iter().any(is_number) =>
            {
                Count::Uncertain
            }
            None => Count::Other,
        }
    }

    fn count_in_returns(&self, source: &Source<'a>, path: &[Step]) -> Count {
        let returned = self.returned(source);
        Count::any(
            returned
                .iter()
                .map(|own| self.count(own, path, self.at_end(self.node_of(source)))),
        )
    }

    fn count_at(&self, symbol: SymbolId, path: &[Step], at: At) -> Count {
        let (other, symbol) = match self.project.resolve(self.file, symbol) {
            Resolved::Local(file, symbol) => (Self { file, ..*self }, symbol),
            _ => return Count::Other,
        };
        let place = ((other.file, symbol), path.to_vec());
        if self.search.open.borrow().len() > MAX_DEPTH {
            return Count::Other;
        }
        if !self.search.open.borrow_mut().insert(place.clone()) {
            return Count::Nothing;
        }
        let count = other.count_of(symbol, path, at, other.file == self.file);
        self.search.open.borrow_mut().remove(&place);
        count
    }

    fn count_of(&self, symbol: SymbolId, path: &[Step], at: At, is_here: bool) -> Count {
        let semantic = self.semantic();
        let nodes = semantic.nodes();
        let declared = semantic.scoping().symbol_declaration(symbol);
        let is_before = |node: NodeId| {
            !is_here
                || self.at(node).end <= at.start
                || self.repeats(node, at)
                || self.function_around(node) != self.function_around(at.node)
        };
        let mut changes = Vec::new();
        for reference in semantic
            .symbol_references(symbol)
            .filter(|own| own.is_write())
        {
            let node = nodes.parent_id(reference.node_id());
            let value = match nodes.kind(node) {
                AstKind::AssignmentExpression(own) => Some((own.operator, &own.right)),
                AstKind::UpdateExpression(_) if path.is_empty() => None,
                _ => return Count::Other,
            };
            changes.push((node, value, path.to_vec()));
        }
        let uses = self.uses(symbol);
        let is_moved = uses.changes.iter().any(|own| {
            matches!(nodes.kind(own.at.node), AstKind::CallExpression(_))
                && own.path.len() <= path.len()
        });
        let moved = moved(path);
        let path = if is_moved { moved.as_slice() } else { path };
        for own in &uses.stores {
            if starts_like(path, &own.path) {
                let path = path[own.path.len()..].to_vec();
                changes.push((
                    own.node,
                    Some((AssignmentOperator::Assign, own.value)),
                    path,
                ));
            }
        }
        for own in &uses.changes {
            if own.path.len() == path.len()
                && starts_like(path, &own.path)
                && let AstKind::AssignmentExpression(own_change) = nodes.kind(own.at.node)
                && !own_change.operator.is_assign()
            {
                let value = Some((own_change.operator, &own_change.right));
                changes.push((own.at.node, value, Vec::new()));
            }
        }
        changes.retain(|(node, ..)| is_before(*node));
        let is_renewal = |node: NodeId| {
            let statement = nodes.parent_id(node);
            let block = nodes.kind(nodes.parent_id(statement)).span();
            is_here
                && matches!(nodes.kind(statement), AstKind::ExpressionStatement(_))
                && matches!(nodes.kind(node), AstKind::AssignmentExpression(own)
                    if own.operator.is_assign())
                && block.start <= at.start
                && at.end <= block.end
                && self.at(node).end <= at.start
        };
        let renewed = changes
            .iter()
            .map(|own| own.0)
            .filter(|own| is_renewal(*own));
        let renewed = renewed.max_by_key(|own| self.at(*own).start);
        if let Some(renewed) = renewed {
            changes.retain(|(node, ..)| self.at(*node).start >= self.at(renewed).start);
        }
        let mut count = match renewed {
            Some(_) => Count::Nothing,
            None => self.count_start(symbol, declared, path),
        };
        for (node, value, path) in changes {
            if count == Count::Other && !self.search.finds_gaps {
                break;
            }
            let Some((operator, value)) = value else {
                count = count.converted();
                continue;
            };
            let is_kept = matches!(nodes.kind(node), AstKind::CallExpression(call)
                if matches!(part(&call.callee), Some(Part::Static(callee))
                    if ["push", "splice", "unshift"].contains(&callee.property.name.as_str())));
            let own = match is_kept {
                true => self.count_kept(value, &path, self.at(node)),
                false => self.count(value, &path, self.at(node)),
            };
            count = match operator.to_binary_operator() {
                Some(operator) => count.after(operator, own),
                None if operator == AssignmentOperator::LogicalOr => count.unless_failed().or(own),
                None => count.or(own),
            };
        }
        count
    }

    fn count_start(&self, symbol: SymbolId, declared: NodeId, path: &[Step]) -> Count {
        let nodes = self.semantic().nodes();
        let at = self.at(declared);
        let own = |pattern: &BindingPattern<'a>| place_in(pattern, symbol, path);
        match nodes.kind(declared) {
            AstKind::VariableDeclarator(declarator) => {
                let Some(own) = own(&declarator.id) else {
                    return Count::Other;
                };
                let default = match default_in(&declarator.id, symbol) {
                    Some(default) => self.count(default, path, at),
                    None => Count::Nothing,
                };
                let outer = nodes.parent_kind(nodes.parent_id(declared));
                default.or(match (outer, &declarator.init) {
                    (_, Some(init)) => self.count_part(&declarator.id, init, &own, at),
                    (AstKind::ForOfStatement(statement), _) => {
                        self.count(&statement.right, &after(Step::Any, &own), at)
                    }
                    (AstKind::ForInStatement(_), _) => Count::Other,
                    _ => Count::Nothing,
                })
            }
            AstKind::FormalParameter(_) => self.count_parameter(symbol, declared, path),
            _ => Count::Other,
        }
    }

    fn count_part(
        &self,
        pattern: &BindingPattern<'a>,
        init: &Expression<'a>,
        path: &[Step],
        at: At,
    ) -> Count {
        if let (BindingPattern::ArrayPattern(pattern), Some(array), [Step::Key(key), rest @ ..]) =
            (pattern, all_elements(init), path)
            && pattern.rest.is_none()
            && pattern.elements.len() <= array.elements.len()
            && let Some(own) = key
                .parse()
                .ok()
                .and_then(|at: usize| array.elements.get(at))
            && let Some(own) = own.as_expression()
        {
            return self.count(own, rest, at);
        }
        self.count(init, path, at)
    }

    fn count_parameter(&self, symbol: SymbolId, declared: NodeId, path: &[Step]) -> Count {
        let nodes = self.semantic().nodes();
        let Some(function) = self.function_around(declared) else {
            return Count::Other;
        };
        let Some(source) = source_of(nodes.kind(function)) else {
            return Count::Other;
        };
        let mut patterns = source.patterns().into_iter().enumerate();
        let own = patterns.find_map(|(at, own)| Some((at, place_in(own, symbol, path)?)));
        let Some((index, own)) = own else {
            return Count::Other;
        };
        let default = match nodes.kind(declared) {
            AstKind::FormalParameter(own) => own.initializer.as_ref(),
            _ => None,
        };
        let default = match default {
            Some(default) if !self.search.finds_gaps => {
                self.count(default, &own, self.at(declared))
            }
            _ => Count::Nothing,
        };
        let around = self.unwrapped(function);
        if let AstKind::ExportDefaultDeclaration(_) = nodes.parent_kind(around) {
            return Count::Other;
        }
        if let AstKind::CallExpression(_) = nodes.parent_kind(around) {
            return default.or(self.count_given(around, index, &own));
        }
        let name = match (nodes.kind(function), nodes.parent_kind(around)) {
            (AstKind::Function(own), _) if own.is_declaration() => own.id.as_ref(),
            (_, AstKind::VariableDeclarator(own)) => own.id.get_binding_identifier(),
            _ => None,
        };
        let Some(name) = name else {
            return Count::Other;
        };
        let names = self.project.names_of((self.file, name.symbol_id()));
        let mut count = default;
        let mut is_named = false;
        for (file, symbol) in names {
            let other = Self { file, ..*self };
            for reference in other.semantic().symbol_references(symbol) {
                let node = other.unwrapped(reference.node_id());
                let mut around = other.semantic().nodes().ancestor_ids(node);
                is_named |= file != self.file || !around.any(|own| own == function);
                count = count.or(other.count_given(node, index, &own));
            }
        }
        match is_named {
            true => count,
            false => Count::Other,
        }
    }

    fn count_given(&self, function: NodeId, index: usize, path: &[Step]) -> Count {
        let nodes = self.semantic().nodes();
        let around = nodes.parent_id(function);
        let call = match nodes.kind(around) {
            AstKind::CallExpression(call) => call,
            AstKind::ExportSpecifier(_) => return Count::Nothing,
            _ => return Count::Other,
        };
        let at = self.at(around);
        if call.callee.span() == nodes.kind(function).span() {
            if call.arguments.iter().any(Argument::is_spread) {
                return Count::Other;
            }
            return match argument(call, index) {
                Some(own) => self.count(own, path, at),
                None => Count::Nothing,
            };
        }
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return Count::Other;
        };
        let item = after(Step::Any, path);
        match (callee.property.name.as_str(), index) {
            (method, 0) if VISITING.contains(&method) => self.count(&callee.object, &item, at),
            (method, 1) if VISITING.contains(&method) && path.is_empty() => Count::Certain,
            ("sort" | "toSorted", _) | ("reduce" | "reduceRight", 1) => {
                self.count(&callee.object, &item, at)
            }
            ("reduce" | "reduceRight", 0) => {
                let start = match argument(call, 1) {
                    Some(start) => self.count(start, path, at),
                    None => self.count(&callee.object, &item, at),
                };
                let source = argument(call, 0).and_then(|own| self.function_in(own));
                start.or(source.map_or(Count::Other, |(other, source)| {
                    other.count_in_returns(&source, path)
                }))
            }
            _ => Count::Other,
        }
    }

    pub fn is_gap_replaced(&self, symbol: SymbolId) -> bool {
        let nodes = self.semantic().nodes();
        let declared = self.semantic().scoping().symbol_declaration(symbol);
        let at = self.at(declared);
        let count = match nodes.kind(declared) {
            AstKind::VariableDeclarator(own) => match (&own.init, place_in(&own.id, symbol, &[])) {
                (Some(init), Some(path)) => self.count_part(&own.id, init, &path, at),
                (None, Some(path)) => match nodes.parent_kind(nodes.parent_id(declared)) {
                    AstKind::ForOfStatement(own) => {
                        self.count(&own.right, &after(Step::Any, &path), at)
                    }
                    _ => Count::Nothing,
                },
                _ => Count::Nothing,
            },
            AstKind::FormalParameter(_) => self.count_parameter(symbol, declared, &[]),
            _ => Count::Nothing,
        };
        count == Count::Missing
    }

    fn endless(&self, symbol: SymbolId) -> Option<Endless> {
        let nodes = self.semantic().nodes();
        let declared = self.semantic().scoping().symbol_declaration(symbol);
        let mut values = Vec::new();
        match nodes.kind(declared) {
            AstKind::VariableDeclarator(own) if own.id.is_binding_identifier() => {
                values.extend(&own.init);
            }
            AstKind::FormalParameter(own) if own.pattern.is_binding_identifier() => {
                let function = self.function_around(declared)?;
                let source = source_of(nodes.kind(function))?;
                let AstKind::CallExpression(call) = nodes.parent_kind(self.unwrapped(function))
                else {
                    return None;
                };
                let Some(Part::Static(callee)) = part(&call.callee) else {
                    return None;
                };
                let is_first = self.parameter_of(&source, symbol)?.0 == 0;
                if !is_first || !callee.property.name.starts_with("reduce") {
                    return None;
                }
                values.extend(argument(call, 1));
                values.extend(self.returned(&source).iter());
            }
            _ => return None,
        }
        let references = self.semantic().symbol_references(symbol);
        values.extend(references.filter(|own| own.is_write()).filter_map(|own| {
            match nodes.parent_kind(own.node_id()) {
                AstKind::AssignmentExpression(own) => Some(&own.right),
                _ => None,
            }
        }));
        if !values.iter().any(|own| self.sign_of(own).is_some()) {
            return None;
        }
        let mut signs = Vec::new();
        let mut others = Count::Nothing;
        for value in values {
            let node = value.get_inner_expression().node_id();
            match self.sign_of(value) {
                Some(sign) => signs.push(sign),
                None => others = others.or(self.count(value, &[], self.at(node))),
            }
        }
        let is_negative = *signs.first()?;
        let is_unusual = signs.iter().any(|own| *own != is_negative);
        Some(Endless {
            is_negative,
            others: if is_unusual { Count::Endless } else { others },
        })
    }

    fn sign_of(&self, value: &Expression<'a>) -> Option<bool> {
        match value.get_inner_expression() {
            Expression::UnaryExpression(own) if own.operator == UnaryOperator::UnaryNegation => {
                Some(!self.sign_of(&own.argument)?)
            }
            _ if is_global(self, value, "Infinity") => Some(false),
            Expression::StaticMemberExpression(own) if is_global(self, &own.object, "Number") => {
                match own.property.name.as_str() {
                    "NEGATIVE_INFINITY" => Some(true),
                    "POSITIVE_INFINITY" => Some(false),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn is_only_kept(&self, value: &Expression<'a>) -> bool {
        let nodes = self.semantic().nodes();
        let mut node = self.unwrapped(value.get_inner_expression().node_id());
        loop {
            let own = nodes.kind(node).span();
            let parent = nodes.parent_id(node);
            return match nodes.kind(parent) {
                AstKind::LogicalExpression(logical) if logical.right.span() == own => {
                    node = self.unwrapped(parent);
                    continue;
                }
                AstKind::ConditionalExpression(choice) if choice.test.span() != own => {
                    node = self.unwrapped(parent);
                    continue;
                }
                AstKind::AssignmentExpression(assignment) => {
                    assignment.operator == AssignmentOperator::Assign
                }
                AstKind::CallExpression(call) => {
                    matches!(part(&call.callee), Some(Part::Static(callee))
                        if ["add", "push", "set", "unshift"]
                            .contains(&callee.property.name.as_str()))
                        && call.callee.span() != own
                }
                AstKind::ArrayExpression(_)
                | AstKind::ExpressionStatement(_)
                | AstKind::ObjectProperty(_)
                | AstKind::ReturnStatement(_)
                | AstKind::VariableDeclarator(_) => true,
                _ => false,
            };
        }
    }
}

fn place_in(pattern: &BindingPattern<'_>, symbol: SymbolId, path: &[Step]) -> Option<Vec<Step>> {
    let place = |at: usize| Step::Key(at.to_string());
    let (own, is_rest) = path_to(pattern, symbol, place)?;
    Some(match is_rest {
        true => [own, moved(path)].concat(),
        false => [&own, path].concat(),
    })
}

fn moved(path: &[Step]) -> Vec<Step> {
    match path.split_first() {
        Some((Step::Key(key), rest)) if key.parse::<usize>().is_ok() => after(Step::Any, rest),
        _ => path.to_vec(),
    }
}

fn default_in<'e, 'a>(
    pattern: &'e BindingPattern<'a>,
    symbol: SymbolId,
) -> Option<&'e Expression<'a>> {
    match pattern {
        BindingPattern::BindingIdentifier(_) => None,
        BindingPattern::AssignmentPattern(own) => match &own.left {
            BindingPattern::BindingIdentifier(name) if name.symbol_id() == symbol => {
                Some(&own.right)
            }
            left => default_in(left, symbol),
        },
        BindingPattern::ObjectPattern(own) => {
            let mut parts = own.properties.iter();
            parts.find_map(|own| default_in(&own.value, symbol))
        }
        BindingPattern::ArrayPattern(own) => {
            let mut parts = own.elements.iter();
            parts.find_map(|own| default_in(own.as_binding_pattern()?, symbol))
        }
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn with_endless(&self, term: Term, symbol: SymbolId) -> Result<Term> {
        if !matches!(term.kind, Kind::Item | Kind::Json | Kind::Owned) {
            return Ok(term);
        }
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        let Some(endless) = copies.endless(symbol) else {
            return Ok(term);
        };
        let number = match endless.is_negative {
            true => format!("-{INFINITY}"),
            false => INFINITY.into(),
        };
        let is_count = endless.others.is_number() || endless.others == Count::Nothing;
        let term = Term { is_count, ..term };
        let code = self.reference(&term)?;
        Ok(match endless.others {
            Count::Endless => return stop("uses `Infinity` as a value"),
            _ if is_count => Term::new(format!("{code}.unwrap_or({number})"), Kind::Number),
            _ => Term::new(format!("{code}.missing_as({number})"), Kind::Scalar),
        })
    }

    pub fn variable_code(&mut self, term: &Term, can_move: bool) -> Result<String> {
        match term.kind == Kind::Number && is_endless(&term.code) {
            true => Ok("None".into()),
            false => self.json_option(term, can_move),
        }
    }

    pub fn with_count(&self, term: Term, expression: &Expression<'a>) -> Result<Term> {
        if let Expression::Identifier(name) = expression.get_inner_expression()
            && let Some(symbol) = self.symbol(name)
        {
            let own = self.with_endless(term.clone(), symbol)?;
            if own.code != term.code {
                return Ok(own);
            }
        }
        let node = expression.get_inner_expression().node_id();
        self.counted(term, (node, false), |copies| {
            match copies.is_only_kept(expression) {
                true => Count::Other,
                false => copies.count(expression, &[], copies.at(node)),
            }
        })
    }

    pub fn with_item_count(&self, term: Term, callback: &Expression<'a>) -> Result<Term> {
        let node = callback.get_inner_expression().node_id();
        self.counted(term, (node, true), |copies| {
            copies.count_given(copies.unwrapped(node), 0, &[])
        })
    }

    pub fn with_target_count(
        &self,
        term: Term,
        assignment: &AssignmentExpression<'a>,
    ) -> Result<Term> {
        self.counted(term, (assignment.node_id(), true), |copies| {
            let at = copies.at(assignment.node_id());
            let (object, key) = match &assignment.left {
                AssignmentTarget::AssignmentTargetIdentifier(name) => {
                    let scoping = copies.semantic().scoping();
                    return match scoping.get_reference(name.reference_id()).symbol_id() {
                        Some(symbol) => copies.count_at(symbol, &[], at),
                        None => Count::Other,
                    };
                }
                AssignmentTarget::StaticMemberExpression(member) => {
                    let key = Some(member.property.name.to_string());
                    (&member.object, step(key))
                }
                AssignmentTarget::ComputedMemberExpression(member) => {
                    (&member.object, step(literal_key(&member.expression)))
                }
                _ => return Count::Other,
            };
            copies.count(object, &[key], at)
        })
    }

    pub fn holds_counts(&self, list: &Expression<'a>) -> Result<bool> {
        let node = list.get_inner_expression().node_id();
        let item = Term::new("item", Kind::Item);
        let item = self.counted(item, (node, true), |copies| {
            copies.count(list, &[Step::Any], copies.at(node))
        });
        Ok(item?.is_count)
    }

    pub fn is_mixed_count(&self, value: &Expression<'a>) -> bool {
        let search = Search::default();
        let copies = Copies::new(self.project, self.file, &search);
        let node = value.get_inner_expression().node_id();
        copies.tested(node, "mixed", |copies| {
            copies.count(value, &[], copies.at(node)) == Count::Mixed
        })
    }

    fn counted(
        &self,
        term: Term,
        (node, is_item): (NodeId, bool),
        count: impl FnOnce(&Copies<'_, '_, 'a>) -> Count,
    ) -> Result<Term> {
        if !matches!(term.kind, Kind::Item | Kind::Json | Kind::Owned) {
            return Ok(term);
        }
        let place = (self.file, node, is_item);
        let known = self.project.counts.borrow().get(&place).copied();
        let found = known.unwrap_or_else(|| {
            let search = Search::default();
            count(&Copies::new(self.project, self.file, &search))
        });
        self.project.counts.borrow_mut().insert(place, found);
        match found {
            Count::Endless => stop("uses `Infinity` as a value"),
            own => Ok(Term {
                is_count: own == Count::Uncertain,
                ..term
            }),
        }
    }
}
