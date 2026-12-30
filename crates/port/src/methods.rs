use oxc::{
    allocator::{Allocator, TakeIn},
    ast::{
        ast::{Expression, Function, ObjectMethodKind, ObjectPropertyKind, Program},
        builder::AstBuilder,
    },
    ast_visit::{VisitMut, walk_mut::walk_object_property_kind},
};

struct Methods<'a> {
    allocator: &'a Allocator,
    build: AstBuilder<'a>,
}

impl<'a> VisitMut<'a> for Methods<'a> {
    fn visit_object_property_kind(&mut self, own: &mut ObjectPropertyKind<'a>) {
        walk_object_property_kind(self, own);
        let ObjectPropertyKind::MethodProperty(method) = own else {
            return;
        };
        if method.kind != ObjectMethodKind::Method {
            return;
        }
        let key = method.key.take_in(&self.allocator);
        let function = method.value.take_in_box(&self.allocator);
        *own = ObjectPropertyKind::new_object_property(
            method.span,
            key,
            Expression::FunctionExpression(function),
            false,
            &self.build,
        );
    }
}

pub fn as_functions<'a>(allocator: &'a Allocator, program: &mut Program<'a>) {
    let mut methods = Methods {
        allocator,
        build: AstBuilder::from_program(allocator, program),
    };
    methods.visit_program(program);
}

pub fn is_method(function: &Function<'_>, source: &str) -> bool {
    let text = function.span.source_text(source);
    text.starts_with(['(', '<'])
}
