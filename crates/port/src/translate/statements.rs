use oxc::{
    ast::ast::{
        AssignmentTarget, BindingPattern, CallExpression, Expression, NewExpression, Statement,
        UnaryOperator, VariableDeclarationKind,
    },
    syntax::operator::AssignmentOperator,
};
use serde_json::Value;

use super::{
    Kind, Output, Part, Result, Stop, Term, Translator, inside, part, stop,
    values::{bare, boolean},
};
use crate::rust::quote;

impl<'a> Translator<'_, 'a> {
    pub fn block(
        &mut self,
        statements: &'a [Statement<'a>],
        tail: Option<Output>,
    ) -> Result<String> {
        self.statements(statements, tail, tail)
    }

    fn statements(
        &mut self,
        statements: &'a [Statement<'a>],
        output: Option<Output>,
        tail: Option<Output>,
    ) -> Result<String> {
        let mut lines = Vec::new();
        for (at, statement) in statements.iter().enumerate() {
            let is_last = at + 1 == statements.len();
            let tail = tail.filter(|_| is_last);
            match statement {
                Statement::ReturnStatement(statement) => {
                    let Some(output) = output else {
                        return stop("returns early");
                    };
                    let code = match &statement.argument {
                        Some(argument) => self.output(argument, output)?,
                        None => self.nothing(output)?,
                    };
                    lines.push(match (tail, code.as_str()) {
                        (Some(_), _) => inside(&code).map(Into::into).unwrap_or(code),
                        (None, "()") => "return;".into(),
                        (None, _) => format!("return {code};"),
                    });
                    return Ok(lines.join("\n"));
                }
                Statement::ThrowStatement(statement) => {
                    if !self.throws {
                        return Err(Stop::Throws);
                    }
                    let error = self.error(&statement.argument)?;
                    lines.push(match tail {
                        Some(_) => format!("Err({error})"),
                        None => format!("return Err({error});"),
                    });
                    return Ok(lines.join("\n"));
                }
                Statement::IfStatement(statement) => {
                    let test = self.condition(&statement.test)?;
                    let yes = branch(&statement.consequent);
                    let no = statement.alternate.as_ref().map(branch);
                    if let Some(test) = test.as_constant() {
                        let taken = if test { Some(yes) } else { no };
                        let Some(taken) = taken else {
                            continue;
                        };
                        lines.push(self.statements(taken, output, tail)?);
                        if ends(taken) || tail.is_some() {
                            return Ok(lines.join("\n"));
                        }
                        continue;
                    }
                    let own_tail = match &no {
                        Some(_) => tail,
                        None => None,
                    };
                    let yes_code = self.statements(yes, output, own_tail)?;
                    let mut code = format!("if {} {{\n{yes_code}\n}}", test.into_code());
                    if let Some(no) = no {
                        let no_code = self.statements(no, output, own_tail)?;
                        code.push_str(&match no {
                            [Statement::IfStatement(_)] => format!(" else {no_code}"),
                            _ => format!(" else {{\n{no_code}\n}}"),
                        });
                        if own_tail.is_some() {
                            lines.push(code);
                            return Ok(lines.join("\n"));
                        }
                    }
                    lines.push(code);
                }
                Statement::BlockStatement(block) => {
                    lines.push(self.statements(&block.body, output, tail)?);
                    if ends(&block.body) || tail.is_some() {
                        return Ok(lines.join("\n"));
                    }
                }
                Statement::VariableDeclaration(declaration) => {
                    if declaration.kind == VariableDeclarationKind::Var {
                        return stop("uses `var`");
                    }
                    for declarator in &declaration.declarations {
                        let term = match &declarator.init {
                            Some(value) => self.value(value),
                            None => stop("declares a variable without a value"),
                        };
                        let term = self.declare(&declarator.id, term, &mut lines);
                        self.bind(&declarator.id, term);
                    }
                }
                Statement::ExpressionStatement(statement) => {
                    if let Some(line) = self.effect(&statement.expression)? {
                        lines.push(line);
                    }
                }
                Statement::EmptyStatement(_) => {}
                other => {
                    return stop(format!("uses {}", self.snippet(other)));
                }
            }
        }
        if let Some(output) = tail {
            let nothing = self.nothing(output)?;
            if nothing != "()" {
                lines.push(nothing);
            }
        }
        Ok(lines.join("\n"))
    }

    fn declare(
        &mut self,
        pattern: &BindingPattern<'a>,
        term: Result<Term>,
        lines: &mut Vec<String>,
    ) -> Result<Term> {
        let term = term?;
        let is_free = term.is_place
            && !(matches!(term.kind, Kind::Json) && term.code.matches(".prop(").count() > 1)
            || matches!(
                term.kind,
                Kind::Constant | Kind::Undefined | Kind::Data | Kind::Translate
            );
        if is_free {
            return Ok(term);
        }
        let name = match pattern {
            BindingPattern::BindingIdentifier(identifier) => self.name(identifier.name.as_str()),
            _ => self.name("source"),
        };
        let is_borrowed = matches!(term.kind, Kind::Json) && !term.is_place;
        let (code, kind) = match is_borrowed {
            true => (format!("{}.cloned()", term.code), Kind::Owned),
            false => (term.code.clone(), term.kind),
        };
        lines.push(format!("let {name} = {};", bare(&code)));
        Ok(match kind {
            Kind::Bool => boolean(name),
            Kind::Json => Term::new(name, kind),
            _ => Term::place(name, kind),
        })
    }

    fn effect(&mut self, expression: &Expression<'a>) -> Result<Option<String>> {
        match expression.get_inner_expression() {
            Expression::AssignmentExpression(assignment)
                if assignment.operator == AssignmentOperator::Assign =>
            {
                let (object, key) = match &assignment.left {
                    AssignmentTarget::StaticMemberExpression(member) => (
                        self.value(&member.object)?,
                        member.property.name.to_string(),
                    ),
                    AssignmentTarget::ComputedMemberExpression(member) => {
                        let object = self.value(&member.object)?;
                        let key = self.value(&member.expression)?;
                        match key.constant {
                            Value::String(key) => (object, key),
                            _ => return stop("sets a property by a computed name"),
                        }
                    }
                    target => return stop(format!("sets {}", self.snippet(target))),
                };
                let value = self.value(&assignment.right)?;
                match object.kind {
                    Kind::Context => {}
                    Kind::Document if object.is_place => self.changes = true,
                    _ => return stop(format!("sets {}", self.snippet(&assignment.left))),
                }
                let value = match object.kind == Kind::Document && value.code.contains(&object.code)
                {
                    true if matches!(value.kind, Kind::Json | Kind::Document) => {
                        let value = self.json_option(&value, false)?;
                        return Ok(Some(format!(
                            "let value = {value};\n{}.assign({}, value);",
                            object.code,
                            quote(&key)
                        )));
                    }
                    true => {
                        let value = self.by_reference(&value)?;
                        return Ok(Some(format!(
                            "let value = {value};\n{}.assign({}, value);",
                            object.code,
                            quote(&key)
                        )));
                    }
                    false => self.by_reference(&value)?,
                };
                Ok(Some(format!(
                    "{}.assign({}, {value});",
                    object.code,
                    quote(&key)
                )))
            }
            Expression::UnaryExpression(unary) if unary.operator == UnaryOperator::Delete => {
                let Some(Part::Static(member)) = part(&unary.argument) else {
                    return stop(format!("uses {}", self.snippet(expression)));
                };
                let object = self.value(&member.object)?;
                let method = match object.kind {
                    Kind::Context => "remove",
                    Kind::Document if object.is_place => {
                        self.changes = true;
                        "shift_remove"
                    }
                    _ => return stop(format!("uses {}", self.snippet(expression))),
                };
                Ok(Some(format!(
                    "{}.{method}({});",
                    object.code,
                    quote(member.property.name.as_str())
                )))
            }
            Expression::AwaitExpression(awaited) => {
                let is_settled = matches!(
                    part(&awaited.argument),
                    Some(Part::Call(call)) if self.snippet(call) == "`Promise.resolve()`"
                );
                match is_settled {
                    true => Ok(None),
                    false => stop(format!("waits for {}", self.snippet(&awaited.argument))),
                }
            }
            _ => match part(expression) {
                Some(Part::Call(call)) => self.header_change(call),
                _ => stop(format!("uses {}", self.snippet(expression))),
            },
        }
    }

    fn header_change(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let unknown = || stop(format!("calls {}", self.snippet(&call.callee)));
        let Some(Part::Static(callee)) = part(&call.callee) else {
            return unknown();
        };
        let method = match callee.property.name.as_str() {
            "append" => "append",
            "delete" => "remove",
            "set" => "insert",
            _ => return unknown(),
        };
        let mut arguments = call
            .arguments
            .iter()
            .filter_map(|item| item.as_expression());
        let Some(name) = arguments.next() else {
            return unknown();
        };
        let object = self.value(&callee.object)?;
        if object.kind != Kind::Headers || object.code != "headers" {
            return stop(format!("calls {}", self.snippet(&call.callee)));
        }
        let Value::String(name) = self.value(name)?.constant else {
            return stop("sets a header by a computed name");
        };
        let name = quote(&name.to_ascii_lowercase());
        self.changes = true;
        if method == "remove" {
            return Ok(Some(format!("headers.remove({name});")));
        }
        let Some(value) = arguments.next() else {
            return stop("sets a header without a value");
        };
        match self.value(value)?.constant {
            Value::String(value) if value.chars().all(|letter| matches!(letter, ' '..='~')) => {
                Ok(Some(format!(
                    "headers.{method}({name}, HeaderValue::from_static({}));",
                    quote(&value)
                )))
            }
            _ => stop("sets a header to a computed value"),
        }
    }

    fn error(&mut self, expression: &Expression<'a>) -> Result<String> {
        let Expression::NewExpression(new) = expression.get_inner_expression() else {
            return stop("throws an unknown error");
        };
        let Expression::Identifier(name) = &new.callee else {
            return stop("throws an unknown error");
        };
        let message = match new
            .arguments
            .first()
            .and_then(|first| first.as_expression())
        {
            Some(message) => self.value(message)?,
            None => Term::constant("".into()),
        };
        let message = match (&message.constant, message.kind) {
            (Value::String(message), _) => quote(message),
            (_, Kind::Text) => message.code,
            _ => return stop("throws an error with a computed message"),
        };
        match name.name.as_str() {
            "Error" => Ok(format!("Error::internal({message}).with_name(\"Error\")")),
            "APIError" => self.api_error(new, message),
            name => stop(format!("throws `{name}`")),
        }
    }

    fn api_error(&mut self, new: &NewExpression<'a>, message: String) -> Result<String> {
        let mut options = Vec::new();
        for argument in new.arguments.iter().skip(1) {
            let Some(argument) = argument.as_expression() else {
                return stop("throws an error with computed options");
            };
            let term = self.value(argument)?;
            if !matches!(term.kind, Kind::Constant | Kind::Undefined) {
                return stop("throws an error with computed options");
            }
            options.push(term.constant);
        }
        let status = options.first().and_then(Value::as_u64).unwrap_or(500);
        let mut code = match status {
            500 => format!("Error::internal({message})"),
            _ => format!(
                "Error::api({message}, StatusCode::{})",
                status_name(status)?
            ),
        };
        let has_data = options
            .get(1)
            .is_some_and(|data| data.as_object().is_some_and(|data| !data.is_empty()));
        if has_data {
            code.push_str(&format!(
                ".with_data(json!({}))",
                crate::rust::json(&options[1])
            ));
        }
        match options.get(2).and_then(Value::as_bool) {
            Some(is_public) if is_public != (status != 500) => {
                code.push_str(&format!(".public({is_public})"));
            }
            _ => {}
        }
        Ok(code)
    }
}

fn status_name(status: u64) -> Result<&'static str> {
    Ok(match status {
        400 => "BAD_REQUEST",
        401 => "UNAUTHORIZED",
        403 => "FORBIDDEN",
        404 => "NOT_FOUND",
        409 => "CONFLICT",
        418 => "IM_A_TEAPOT",
        422 => "UNPROCESSABLE_ENTITY",
        429 => "TOO_MANY_REQUESTS",
        503 => "SERVICE_UNAVAILABLE",
        _ => return stop(format!("throws an error with status {status}")),
    })
}

pub fn branch<'a>(statement: &'a Statement<'a>) -> &'a [Statement<'a>] {
    match statement {
        Statement::BlockStatement(block) => &block.body,
        other => std::slice::from_ref(other),
    }
}

fn ends(statements: &[Statement<'_>]) -> bool {
    matches!(
        statements.last(),
        Some(Statement::ReturnStatement(_) | Statement::ThrowStatement(_))
    )
}
