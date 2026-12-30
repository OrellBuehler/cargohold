use oxc::ast::ast::{
    BindingPattern, CallExpression, Expression, ObjectExpression, ObjectPropertyKind, Statement,
};
use oxc::semantic::SymbolId;

use super::{
    Body, Kind, Local, Part, Result, Source, Term, Translator, calls::single,
    functions::function_of, part, source_of, stop,
};
use crate::{json, project::FileId};

#[derive(Clone)]
pub struct Made<'a> {
    call: &'a CallExpression<'a>,
    key: Option<String>,
}

fn property<'e, 'a>(object: &'e ObjectExpression<'a>, name: &str) -> Option<&'e Expression<'a>> {
    object
        .properties
        .iter()
        .find_map(|property| match property {
            ObjectPropertyKind::ObjectProperty(own) if json::key(&own.key)? == name => {
                Some(&own.value)
            }
            _ => None,
        })
}

fn result_after<'a>(body: Body<'a>) -> Option<(&'a [Statement<'a>], &'a Expression<'a>)> {
    let Body::Statements(statements) = body else {
        return Some((&[], single(body)?));
    };
    let (Statement::ReturnStatement(last), steps) = statements.split_last()? else {
        return None;
    };
    let is_plain = steps.iter().all(|step| match step {
        Statement::FunctionDeclaration(_) => true,
        Statement::VariableDeclaration(own) => own.kind.is_const(),
        _ => false,
    });
    is_plain.then_some((steps, last.argument.as_ref()?))
}

impl<'a> Translator<'_, 'a> {
    fn maker<'e>(
        &self,
        callee: &'e Expression<'a>,
    ) -> Option<(&'e CallExpression<'a>, Option<String>)>
    where
        'a: 'e,
    {
        let (object, key) = match part(callee) {
            Some(Part::Static(member)) => (&member.object, Some(member.property.name.to_string())),
            _ => (callee, None),
        };
        match (object.get_inner_expression(), part(object)) {
            (Expression::Identifier(name), _) => {
                let made = self.made.get(&self.symbol(name)?)?;
                match (&made.key, key) {
                    (own, None) => Some((made.call, own.clone())),
                    (None, key) => Some((made.call, key)),
                    _ => None,
                }
            }
            (_, Some(Part::Call(call))) => Some((call, key)),
            _ => None,
        }
    }

    fn function_in(&self, file: FileId, value: &Expression<'a>) -> Option<Source<'a>> {
        let semantic = &self.project.files[file].semantic;
        if let Expression::Identifier(name) = value.get_inner_expression() {
            let symbol = semantic.scoping().get_reference(name.reference_id());
            return function_of(self.project, file, symbol.symbol_id()?);
        }
        let node = match value.get_inner_expression() {
            Expression::ArrowFunctionExpression(arrow) => arrow.node_id(),
            Expression::FunctionExpression(function) => function.node_id(),
            _ => return None,
        };
        source_of(semantic.nodes().kind(node))
    }

    fn result_of(&mut self, call: &CallExpression<'a>) -> Option<(FileId, &'a Expression<'a>)> {
        let (file, source) = match self.made_function(&call.callee) {
            Some((_, file, source)) => (file, source),
            None => self.function_called(&call.callee)?,
        };
        if source.is_async {
            return None;
        }
        Some((file, result_after(source.body)?.1.get_inner_expression()))
    }

    fn made_function<'e>(
        &mut self,
        callee: &'e Expression<'a>,
    ) -> Option<(&'e CallExpression<'a>, FileId, Source<'a>)>
    where
        'a: 'e,
    {
        let (call, key) = self.maker(callee)?;
        let (file, body) = self.result_of(call)?;
        let value = match (body, key) {
            (body, None) => body,
            (Expression::ObjectExpression(object), Some(key)) => property(object, &key)?,
            _ => return None,
        };
        Some((call, file, self.function_in(file, value)?))
    }

    pub fn is_made(&mut self, callee: &Expression<'a>) -> bool {
        self.made_function(callee).is_some()
    }

    pub fn made_by(&mut self, callee: &Expression<'a>) -> Result<(Self, Source<'a>)> {
        let Some((call, _, source)) = self.made_function(callee) else {
            return stop(format!("calls {}", self.snippet(callee)));
        };
        let (mut inner, maker) = self.prepared(call)?;
        if let Some((steps @ [_, ..], _)) = result_after(maker.body)
            && !inner.statements(steps, None, None)?.is_empty()
        {
            return stop(format!("calls {}", self.snippet(callee)));
        }
        Ok((inner, source))
    }

    fn is_steady(&mut self, value: &Expression<'a>) -> bool {
        if self.function_at(value).is_some() {
            return true;
        }
        match (value.get_inner_expression(), part(value)) {
            (Expression::ObjectExpression(object), _) => {
                let mut properties = object.properties.iter();
                properties.all(|property| match property {
                    ObjectPropertyKind::ObjectProperty(own) => self.is_steady(&own.value),
                    _ => false,
                })
            }
            (Expression::Identifier(name), _) => {
                let scoping = self.project.files[self.file].semantic.scoping();
                match self.symbol(name) {
                    Some(symbol) if scoping.symbol_is_mutated(symbol) => false,
                    Some(symbol) => !self.is_changed(symbol),
                    None => name.name == "undefined",
                }
            }
            (_, Some(Part::Static(_))) => {
                matches!(self.value(value), Ok(Term { is_place: true, kind, .. })
                    if matches!(kind, Kind::Cms | Kind::Request))
            }
            _ => json::literal(value).is_some(),
        }
    }

    pub fn keeps_maker(&mut self, pattern: &BindingPattern<'a>, value: &'a Expression<'a>) -> bool {
        let Some(Part::Call(call)) = part(value) else {
            return false;
        };
        let Some((file, body)) = self.result_of(call) else {
            return false;
        };
        let mut names: Vec<(SymbolId, String, Option<String>)> = Vec::new();
        match (pattern, body) {
            (BindingPattern::BindingIdentifier(name), body) => {
                let is_function = self.function_in(file, body).is_some();
                let has_function = matches!(body, Expression::ObjectExpression(object)
                    if object.properties.iter().any(|property| matches!(property,
                        ObjectPropertyKind::ObjectProperty(own)
                            if self.function_in(file, &own.value).is_some())));
                if !is_function && !has_function {
                    return false;
                }
                names.push((name.symbol_id(), name.name.to_string(), None));
            }
            (BindingPattern::ObjectPattern(pattern), Expression::ObjectExpression(object)) => {
                for own in &pattern.properties {
                    let (Some(name), Some(key)) =
                        (own.value.get_binding_identifier(), json::key(&own.key))
                    else {
                        return false;
                    };
                    let value = property(object, &key);
                    if value
                        .and_then(|value| self.function_in(file, value))
                        .is_none()
                    {
                        return false;
                    }
                    names.push((name.symbol_id(), name.name.to_string(), Some(key)));
                }
            }
            _ => return false,
        }
        let arguments = call.arguments.iter();
        let is_steady = arguments
            .map(|own| own.as_expression())
            .all(|own| own.is_some_and(|own| self.is_steady(own)));
        if !is_steady {
            return false;
        }
        for (symbol, name, key) in names {
            let reason = format!("uses `{name}` as a value");
            self.locals
                .insert(symbol, Local::Unavailable(reason.into()));
            self.made.insert(symbol, Made { call, key });
        }
        true
    }
}
