use std::collections::BTreeMap;

use oxc::ast::{
    AstKind,
    ast::{
        Argument, ArrayExpressionElement, CallExpression, Expression, IdentifierReference,
    },
};

use super::{checked_environment, functions::function_of};
use crate::{
    graph::Graph,
    project::{File, FileId, Project, Resolved},
    schemas::keys,
};

const MAX_DEPTH: usize = 3;

pub fn variables(project: &Project<'_>, graph: &Graph) -> BTreeMap<String, String> {
    let mut variables = project.variables();
    for (file, own) in project.files.iter().enumerate() {
        let scoping = own.semantic.scoping();
        for symbol in scoping.symbol_ids() {
            let Some((_, schema)) = checked_environment(project, graph, file, symbol) else {
                continue;
            };
            let at = scoping.symbol_span(symbol).start;
            for name in keys(graph, &schema) {
                let location = || project.line(file, at);
                variables.entry(name.into()).or_insert_with(location);
            }
        }
        for node in own.semantic.nodes() {
            if let AstKind::ComputedMemberExpression(member) = node.kind()
                && own.is_environment(&member.object)
            {
                for name in listed(own, &member.expression).unwrap_or_default() {
                    let location = || project.line(file, member.span.start);
                    variables.entry(name).or_insert_with(location);
                }
            }
            if let AstKind::CallExpression(call) = node.kind()
                && let Some(Argument::StringLiteral(name)) =
                    named_variable(project, file, call, MAX_DEPTH)
                && let Some(name) = name.value.as_str()
            {
                let location = || project.line(file, call.span.start);
                variables.entry(name.into()).or_insert_with(location);
            }
        }
    }
    variables
}

fn listed(own: &File<'_>, name: &Expression<'_>) -> Option<Vec<String>> {
    let scoping = own.semantic.scoping();
    let nodes = own.semantic.nodes();
    let symbol = |name: &IdentifierReference<'_>| {
        let reference = scoping.get_reference(name.reference_id());
        reference.symbol_id()
    };
    let Expression::Identifier(name) = name else {
        return None;
    };
    let declaration = scoping.symbol_declaration(symbol(name)?);
    let around = nodes.ancestor_kinds(declaration).take(MAX_DEPTH + 1);
    let mut list = around.filter_map(|parent| match parent {
        AstKind::ForOfStatement(each) => Some(&each.right),
        AstKind::CallExpression(call) => match &call.callee {
            Expression::StaticMemberExpression(member) => Some(&member.object),
            _ => None,
        },
        _ => None,
    });
    let mut list = list.next()?.get_inner_expression();
    if let Expression::Identifier(name) = list {
        list = own.initializer(symbol(name)?)?.get_inner_expression();
    }
    let Expression::ArrayExpression(list) = list else {
        return None;
    };
    let names = list.elements.iter().map(|item| match item {
        ArrayExpressionElement::StringLiteral(name) => Some(name.value.as_str()?.to_string()),
        _ => None,
    });
    names.collect()
}

fn named_variable<'e, 'a>(
    project: &Project<'a>,
    file: FileId,
    call: &'e CallExpression<'a>,
    depth: usize,
) -> Option<&'e Argument<'a>> {
    let Expression::Identifier(callee) = &call.callee else {
        return None;
    };
    let scoping = project.files[file].semantic.scoping();
    let symbol = scoping
        .get_reference(callee.reference_id())
        .symbol_id()
        .filter(|_| !call.arguments.is_empty())?;
    let Resolved::Local(file, symbol) = project.resolve(file, symbol) else {
        return None;
    };
    let source = function_of(project, file, symbol)?;
    let own = &project.files[file];
    let nodes = own.semantic.nodes();
    let names_variable = |at: &usize| {
        let parameter = source.parameters.items.get(*at)?;
        let name = parameter.pattern.get_binding_identifier()?;
        let mut references = own.semantic.symbol_references(name.symbol_id());
        references.find(|reference| match nodes.parent_kind(reference.node_id()) {
            AstKind::ComputedMemberExpression(member) => own.is_environment(&member.object),
            AstKind::CallExpression(inner) if depth > 0 => {
                let given = named_variable(project, file, inner, depth - 1);
                matches!(given, Some(Argument::Identifier(given)) if given.name == name.name)
            }
            _ => false,
        })
    };
    let at = (0..call.arguments.len()).find(|at| names_variable(at).is_some())?;
    call.arguments.get(at)
}
