use std::collections::HashMap;

use oxc::{
    ast::{
        AstKind,
        ast::{
            ArrayExpression, ArrayExpressionElement, Expression, IdentifierReference,
            ObjectExpression, ObjectMethodKind, ObjectPropertyKind,
        },
    },
    semantic::SymbolId,
    span::Span,
};
use serde_json::{Value, json};

use crate::{
    graph::{Graph, Node, NodeIndex, NodeKind},
    json,
    project::{FileId, Project, Resolved, SiteId},
};

const MAX_DEPTH: usize = 5;

struct Literals<'p, 'a> {
    graph: &'p Graph,
    project: &'p Project<'a>,
    file: FileId,
    environment: &'p [(String, Value)],
    nodes: Vec<Node>,
    sites: Vec<(SiteId, Value)>,
    captured: HashMap<NodeIndex, Vec<SymbolId>>,
    holds_functions: bool,
}

pub fn add(graph: &mut Graph, project: &Project<'_>) {
    let mut last: Option<(FileId, Span)> = None;
    let mut found = HashMap::new();
    let functions: HashMap<SiteId, NodeIndex> = graph
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| matches!(node.kind, NodeKind::Function { .. }))
        .filter_map(|(index, node)| Some((node.site?, index)))
        .collect();
    for site in 0..project.sites.len() {
        let own = &project.sites[site];
        if last.is_some_and(|(file, span)| file == own.file && span.contains_inclusive(own.span)) {
            continue;
        }
        let mut around = project.functions_around(site);
        let Some(around) = around.find_map(|site| functions.get(&site)) else {
            continue;
        };
        let NodeKind::Function { environment, .. } = &graph.nodes[*around].kind else {
            continue;
        };
        let mut literals = Literals {
            graph,
            project,
            file: own.file,
            environment,
            nodes: Vec::new(),
            sites: Vec::new(),
            captured: HashMap::new(),
            holds_functions: false,
        };
        let value = match project.kind(site) {
            AstKind::ArrayExpression(array) => literals.array(array),
            AstKind::ObjectExpression(object) => literals.object(object),
            _ => None,
        };
        if value.is_none() || !literals.holds_functions {
            continue;
        }
        let Literals {
            nodes,
            sites,
            captured,
            ..
        } = literals;
        last = Some((own.file, own.span));
        found.extend(sites);
        let start = graph.nodes.len();
        graph
            .references
            .extend((start..).take(nodes.len()).map(reference));
        graph.nodes.extend(nodes);
        graph.captured.extend(captured);
    }
    graph.literals = found;
}

fn holds_functions(graph: &Graph, value: &Value, depth: usize) -> bool {
    let holds = |value: &Value| depth < MAX_DEPTH && holds_functions(graph, value, depth + 1);
    graph.is_function(value)
        || graph.array(value).into_iter().flatten().any(holds)
        || graph
            .object(value)
            .into_iter()
            .flatten()
            .any(|(_, value)| holds(value))
}

fn reference(index: usize) -> Value {
    json!({ "$": index })
}

impl<'a> Literals<'_, 'a> {
    fn add(&mut self, span: Span, kind: NodeKind) -> Option<Value> {
        let site = self.project.site_of(self.file, span)?;
        let value = reference(self.graph.nodes.len() + self.nodes.len());
        self.nodes.push(Node {
            kind,
            site: Some(site),
            call: None,
            changes: None,
            place: None,
            result: None,
            schema: None,
        });
        self.sites.push((site, value.clone()));
        Some(value)
    }

    fn array(&mut self, array: &ArrayExpression<'a>) -> Option<Value> {
        let mut items = Vec::new();
        for element in &array.elements {
            match element {
                ArrayExpressionElement::SpreadElement(spread) => {
                    let list = self.value(&spread.argument)?;
                    items.extend(self.graph.array(self.known(&list)?)?.to_vec());
                }
                element => items.push(self.value(element.as_expression()?)?),
            }
        }
        self.add(array.span, NodeKind::Array { items })
    }

    fn object(&mut self, object: &ObjectExpression<'a>) -> Option<Value> {
        let mut properties: Vec<(String, Value)> = Vec::new();
        for property in &object.properties {
            let added = match property {
                ObjectPropertyKind::SpreadProperty(spread) => {
                    let object = self.value(&spread.argument)?;
                    self.graph.object(self.known(&object)?)?.to_vec()
                }
                ObjectPropertyKind::ObjectProperty(property) => {
                    vec![(json::key(&property.key)?, self.value(&property.value)?)]
                }
                ObjectPropertyKind::MethodProperty(method)
                    if method.kind == ObjectMethodKind::Method =>
                {
                    vec![(json::key(&method.key)?, self.function(method.value.span)?)]
                }
                _ => return None,
            };
            for (key, value) in added {
                properties.retain(|(own, _)| *own != key);
                properties.push((key, value));
            }
        }
        self.add(object.span, NodeKind::Object { properties })
    }

    fn known<'v>(&self, value: &'v Value) -> Option<&'v Value> {
        let index = value.get("$")?.as_u64()? as usize;
        (index < self.graph.nodes.len()).then_some(value)
    }

    fn value(&mut self, expression: &Expression<'a>) -> Option<Value> {
        match expression.get_inner_expression() {
            Expression::ArrayExpression(array) => self.array(array),
            Expression::ObjectExpression(object) => self.object(object),
            Expression::ArrowFunctionExpression(function) => self.function(function.span),
            Expression::FunctionExpression(function) => self.function(function.span),
            Expression::Identifier(name) => match (self.symbol(name), name.name.as_str()) {
                (None, "undefined") => Some(json!({ "$undefined": true })),
                (symbol, name) => {
                    let place = self.project.resolve(self.file, symbol?);
                    let is_fixed = !self.project.is_changed(&place)
                        && !matches!(place, Resolved::Local(file, symbol)
                            if self.project.is_set_later(file, symbol));
                    let mut environment = self.environment.iter();
                    let known = match environment.find(|(own, _)| own == name) {
                        Some((_, value)) => value,
                        None => self.graph.known(self.file, name)?,
                    };
                    self.holds_functions |= holds_functions(self.graph, known, 0);
                    (is_fixed && self.is_at_top(symbol?)).then(|| known.clone())
                }
            },
            Expression::StaticMemberExpression(member) => {
                let object = self.value(&member.object)?;
                let key = member.property.name.as_str();
                let value = self.graph.member(self.known(&object)?, key)?.clone();
                (!self.project.is_changed_part(key)).then_some(value)
            }
            _ => json::literal(expression),
        }
    }

    fn symbol(&self, name: &IdentifierReference<'a>) -> Option<SymbolId> {
        let scoping = self.project.files[self.file].semantic.scoping();
        scoping.get_reference(name.reference_id()).symbol_id()
    }

    fn is_at_top(&self, symbol: SymbolId) -> bool {
        let scoping = self.project.files[self.file].semantic.scoping();
        scoping.symbol_scope_id(symbol) == scoping.root_scope_id()
    }

    fn function(&mut self, span: Span) -> Option<Value> {
        let semantic = &self.project.files[self.file].semantic;
        let scoping = semantic.scoping();
        let mut captured = Vec::new();
        for node in semantic.nodes().iter() {
            let AstKind::IdentifierReference(name) = node.kind() else {
                continue;
            };
            let reference = scoping.get_reference(name.reference_id());
            let Some(symbol) = reference.symbol_id() else {
                continue;
            };
            let is_inside = |other: Span| span.contains_inclusive(other);
            if is_inside(name.span)
                && reference.is_value()
                && !self.is_at_top(symbol)
                && !is_inside(scoping.symbol_span(symbol))
            {
                captured.push(symbol);
            }
        }
        if !captured.is_empty() {
            let index = self.graph.nodes.len() + self.nodes.len();
            self.captured.insert(index, captured);
        }
        self.holds_functions = true;
        let kind = NodeKind::Function {
            name: String::new(),
            source: None,
            environment: self.environment.to_vec(),
            properties: Vec::new(),
        };
        self.add(span, kind)
    }
}
