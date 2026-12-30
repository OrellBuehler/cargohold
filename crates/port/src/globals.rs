use std::collections::HashSet;

use oxc::{
    allocator::Allocator,
    ast::{
        ast::{Argument, BindingIdentifier, Expression, Program},
        builder::AstBuilder,
    },
    ast_visit::{Visit, VisitMut, walk_mut::walk_expression},
};

use crate::project::{FileId, Project, Resolved};

const MAX_STEPS: usize = 4;
const OBJECT: &str = "globalThis";
const GLOBALS: &[&str] = &[
    "AbortController",
    "AbortSignal",
    "Array",
    "BigInt",
    "Boolean",
    "Buffer",
    "Date",
    "Error",
    "FormData",
    "Headers",
    "Intl",
    "JSON",
    "Map",
    "Math",
    "Number",
    "Object",
    "Promise",
    "RegExp",
    "Request",
    "Response",
    "Set",
    "String",
    "URL",
    "URLSearchParams",
    "clearInterval",
    "clearTimeout",
    "console",
    "crypto",
    "decodeURI",
    "decodeURIComponent",
    "encodeURI",
    "encodeURIComponent",
    "fetch",
    "isNaN",
    "parseFloat",
    "parseInt",
    "process",
    "setInterval",
    "setTimeout",
    "structuredClone",
];

#[derive(Default)]
struct Names<'a>(HashSet<&'a str>);

impl<'a> Visit<'a> for Names<'a> {
    fn visit_binding_identifier(&mut self, own: &BindingIdentifier<'a>) {
        self.0.insert(own.name.as_str());
    }
}

struct Shorter<'a> {
    build: AstBuilder<'a>,
    names: HashSet<&'a str>,
}

impl<'a> VisitMut<'a> for Shorter<'a> {
    fn visit_expression(&mut self, own: &mut Expression<'a>) {
        walk_expression(self, own);
        let Expression::StaticMemberExpression(member) = own else {
            return;
        };
        let name = member.property.name;
        if member.object.get_inner_expression().is_specific_id(OBJECT)
            && GLOBALS.contains(&name.as_str())
            && !self.names.contains(name.as_str())
        {
            *own = Expression::new_identifier(member.property.span, name, &self.build);
        }
    }
}

pub fn shorten<'a>(allocator: &'a Allocator, program: &mut Program<'a>) {
    if !program.source_text.contains(OBJECT) {
        return;
    }
    let mut names = Names::default();
    names.visit_program(program);
    let mut shorter = Shorter {
        build: AstBuilder::from_program(allocator, program),
        names: names.0,
    };
    shorter.visit_program(program);
}

impl<'a> Project<'a> {
    pub fn global_behind(
        &self,
        file: FileId,
        callee: &Expression<'a>,
        steps: usize,
    ) -> Option<String> {
        let Expression::Identifier(name) = callee.get_inner_expression() else {
            return None;
        };
        let scoping = self.files[file].semantic.scoping();
        let symbol = scoping.get_reference(name.reference_id()).symbol_id()?;
        let Resolved::Local(file, symbol) = self.resolve(file, symbol) else {
            return None;
        };
        if self.files[file]
            .semantic
            .scoping()
            .symbol_is_mutated(symbol)
        {
            return None;
        }
        let own = self.files[file].initializer(symbol)?.get_inner_expression();
        match own {
            Expression::ArrowFunctionExpression(arrow) => {
                let rest = arrow.params.rest.as_ref()?;
                let rest = rest.rest.argument.get_binding_identifier()?;
                let call = arrow.get_expression()?.get_inner_expression();
                let (Expression::CallExpression(call), []) = (call, &arrow.params.items[..]) else {
                    return None;
                };
                let [Argument::SpreadElement(given)] = &call.arguments[..] else {
                    return None;
                };
                let is_rest = given.argument.is_specific_id(rest.name.as_str());
                let name = self.global_name(file, &call.callee, steps)?;
                is_rest.then_some(name)
            }
            _ => self.global_name(file, own, steps),
        }
    }

    pub fn global_name(&self, file: FileId, own: &Expression<'a>, steps: usize) -> Option<String> {
        let scoping = self.files[file].semantic.scoping();
        match own.get_inner_expression() {
            Expression::Identifier(name) => {
                let reference = scoping.get_reference(name.reference_id());
                match reference.symbol_id() {
                    Some(_) if steps < MAX_STEPS => self.global_behind(file, own, steps + 1),
                    Some(_) => None,
                    None => GLOBALS
                        .contains(&name.name.as_str())
                        .then(|| name.name.to_string()),
                }
            }
            Expression::StaticMemberExpression(member) => {
                let Expression::Identifier(object) = member.object.get_inner_expression() else {
                    return None;
                };
                let reference = scoping.get_reference(object.reference_id());
                let is_global = reference.symbol_id().is_none();
                (is_global && GLOBALS.contains(&object.name.as_str()))
                    .then(|| format!("{}.{}", object.name, member.property.name))
            }
            _ => None,
        }
    }
}
