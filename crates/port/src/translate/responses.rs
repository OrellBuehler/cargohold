use oxc::{
    ast::{
        AstKind,
        ast::{
            Argument, ArrayExpression, BinaryOperator, Expression, IfStatement, LogicalOperator,
            Statement,
        },
    },
    semantic::SymbolId,
};
use serde_json::Value;

use super::{
    Kind, Local, Part, Result, Sink, Term, Translator,
    errors::status_name,
    is_whole,
    outputs::constant_json,
    part,
    several::Several,
    statements::branch,
    stop,
    values::{Property, bare},
};
use crate::rust::quote;

pub const RESPONSE_AS_VALUE: &str = "uses a response as a value";

#[derive(Clone, Default, PartialEq)]
pub struct Answers {
    pub key: Option<String>,
    pub has_values: bool,
    pub is_whole: bool,
    pub parts: Several,
}

pub fn answered_value(answer: &Term) -> Term {
    Term {
        is_place: answer.is_place,
        ..Term::new(format!("{}.value", answer.code), Kind::Owned)
    }
}

pub fn optional(term: &Term) -> Option<String> {
    match term.kind {
        Kind::Constant if term.constant.is_null() => Some("None".into()),
        Kind::MaybeResponse => Some(term.code.clone()),
        Kind::Response => Some(format!("Some({})", bare(&term.code))),
        Kind::Undefined if term.code == "None" => Some("None".into()),
        _ => None,
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn other_response(&mut self, left: &Term, right: &Term) -> Result<Term> {
        let (first, second, kind) = match (right.kind, optional(right)) {
            (Kind::Response, _) => ("response", right.code.clone(), Kind::Response),
            (_, Some(second)) => ("Some(response)", second, Kind::MaybeResponse),
            _ => return stop("chooses between a response and a value"),
        };
        let code = format!(
            "match {} {{\nSome(response) => {first},\nNone => {second},\n}}",
            left.code
        );
        Ok(Term::new(code, kind))
    }

    pub fn response(&mut self, expression: &Expression<'a>) -> Result<String> {
        let inner = expression.get_inner_expression();
        if let Expression::AwaitExpression(awaited) = inner {
            return self.response(&awaited.argument);
        }
        self.must_throw()?;
        if let Expression::LogicalExpression(logical) = inner
            && logical.operator != LogicalOperator::And
        {
            let left = self.value(&logical.left)?;
            if left.kind == Kind::MaybeResponse {
                let right = self.response(&logical.right)?;
                return Ok(format!(
                    "match {} {{\nSome(response) => Ok(response),\nNone => {{\n{right}\n}}\n}}",
                    left.code
                ));
            }
        }
        let term = self.value(expression)?;
        match term.kind {
            Kind::Response => Ok(self.leaf(bare(&term.code))),
            Kind::MaybeResponse => Ok(format!("{}.answered()", term.code)),
            Kind::Answer if term.constant.is_null() => {
                Ok(format!("{}.response.answered()", term.code))
            }
            _ => stop(format!("returns {}", self.snippet(expression))),
        }
    }

    pub fn new_response(
        &mut self,
        name: &str,
        arguments: &[Argument<'a>],
    ) -> Result<Option<String>> {
        let first = arguments.first().and_then(Argument::as_expression);
        let second = arguments.get(1).and_then(Argument::as_expression);
        let is_response = matches!(
            name.trim_matches('`').trim_start_matches("Next"),
            "Response" | "Response.json" | "Response.redirect"
        );
        if !is_response {
            return Ok(None);
        }
        self.must_throw()?;
        match (name.trim_matches('`').trim_start_matches("Next"), first) {
            ("Response.json", Some(body)) => {
                let body = self.poured(Some(Sink::Json), |own| {
                    let body = own.value(body)?;
                    Ok(match body.kind {
                        Kind::Constant => format!("&{}", constant_json(&body.constant)),
                        Kind::Fields(_) if own.reference(&body).is_ok() => {
                            format!("&{}", body.code)
                        }
                        Kind::Json if !body.is_place => format!("& {}", body.code),
                        _ => format!("&{}", own.reference(&body)?),
                    })
                })?;
                let (status, headers) = self.response_options(second)?;
                Ok(Some(format!("json_response({status}, {body}){headers}")))
            }
            ("Response.redirect", Some(address)) => {
                let address = self.value(address)?;
                let address = self.by_reference(&address)?;
                let status = match second {
                    Some(status) => self.status(status)?,
                    None if name.starts_with("`Next") => "StatusCode::TEMPORARY_REDIRECT".into(),
                    None => "StatusCode::FOUND".into(),
                };
                Ok(Some(format!(
                    "empty_response({status}).with_header(\"Location\", {address})"
                )))
            }
            ("Response", _) => {
                let (status, headers) = self.response_options(second)?;
                let body = match first {
                    Some(body) => self.value(body)?,
                    None => Term::undefined(),
                };
                let is_empty = body.kind == Kind::Undefined
                    || body.kind == Kind::Constant && body.constant.is_null();
                Ok(Some(match (is_empty, body.kind) {
                    (true, _) => format!("empty_response({status}){headers}"),
                    (_, Kind::Raw) => {
                        let clone = if body.is_place { ".clone()" } else { "" };
                        format!("bytes_response({status}, {}{clone}){headers}", body.code)
                    }
                    (_, Kind::Scalar | Kind::Text) | (_, Kind::Constant) => {
                        let body = self.by_reference(&body)?;
                        format!("text_response({status}, {body}){headers}")
                    }
                    _ => return stop("returns a response with an unusual body"),
                }))
            }
            _ => Ok(None),
        }
    }

    fn response_options(&mut self, options: Option<&Expression<'a>>) -> Result<(String, String)> {
        let mut status = "StatusCode::OK".to_string();
        let mut headers = String::new();
        let options = match options.map(Expression::get_inner_expression) {
            None => return Ok(("StatusCode::OK".into(), headers)),
            Some(Expression::ObjectExpression(options)) => self.properties(options)?,
            Some(options) => vec![Property::Spread(options)],
        };
        for (at, option) in options.into_iter().enumerate() {
            match option {
                Property::Spread(options) if at == 0 => {
                    let options = self.object_of(options)?;
                    if options.kind == Kind::Undefined {
                        continue;
                    }
                    let own = self.member(&options, "status")?;
                    status = self.status_of(&own)?;
                    let own = self.member(&options, "headers")?;
                    headers = self.headers_of(&own)?;
                }
                Property::Value(key, value) if key == "status" => {
                    status = self.status(value)?;
                }
                Property::Value(key, value) if key == "headers" => {
                    headers = self.own_headers(value)?;
                }
                Property::Value(key, _) if key == "statusText" => {}
                _ => return stop("computes the options of a response"),
            }
        }
        Ok((status, headers))
    }

    pub fn status(&mut self, status: &Expression<'a>) -> Result<String> {
        if let Expression::ConditionalExpression(choice) = status.get_inner_expression() {
            let test = self.condition(&choice.test)?;
            if test.as_constant().is_none() {
                let yes = self.status(&choice.consequent)?;
                let no = self.status(&choice.alternate)?;
                return Ok(format!(
                    "if {} {{ {yes} }} else {{ {no} }}",
                    test.into_test()
                ));
            }
        }
        let status = self.value(status)?;
        self.status_of(&status)
    }

    fn status_of(&mut self, status: &Term) -> Result<String> {
        match (status.kind, status.constant.as_u64()) {
            (Kind::Undefined, _) => Ok("StatusCode::OK".into()),
            (_, Some(status)) => Ok(format!("StatusCode::{}", status_name(status)?)),
            _ => Ok(format!("status_code({})?", self.by_reference(status)?)),
        }
    }

    fn headers_of(&mut self, headers: &Term) -> Result<String> {
        Ok(match headers.kind {
            Kind::Headers => format!(".with_headers(&{})", headers.code),
            Kind::Undefined => String::new(),
            _ => format!(".with_headers(&headers({})?)", self.by_reference(headers)?),
        })
    }

    fn own_headers(&mut self, value: &Expression<'a>) -> Result<String> {
        if let Some(Part::Call(call)) = part(value)
            && self.package_function(&call.callee).as_deref() == Some("headersWithCors")
            && let Some(Expression::ObjectExpression(options)) = call
                .arguments
                .first()
                .and_then(Argument::as_expression)
                .map(Expression::get_inner_expression)
        {
            let options = self.properties(options)?;
            let headers = options.iter().find_map(|option| match option {
                Property::Value(key, value) if key == "headers" => Some(*value),
                _ => None,
            });
            return match headers {
                Some(headers) => self.own_headers(headers),
                None => stop("computes the headers of a response"),
            };
        }
        let list = match value.get_inner_expression() {
            Expression::ObjectExpression(list) => Some(list),
            Expression::NewExpression(new) if self.snippet(&new.callee) == "`Headers`" => {
                match new.arguments.first().and_then(Argument::as_expression) {
                    None => return Ok(String::new()),
                    Some(first) => match first.get_inner_expression() {
                        Expression::ObjectExpression(list) => Some(list),
                        _ => None,
                    },
                }
            }
            _ => None,
        };
        let list = match list {
            Some(list) => self.properties(list)?,
            None => vec![Property::Spread(value)],
        };
        let is_plain = |own: &Property| matches!(own, Property::Value(..));
        if !list.iter().all(is_plain) {
            let term = self.object_of(value)?;
            return self.headers_of(&term);
        }
        let mut code = String::new();
        for header in list {
            let Property::Value(name, value) = header else {
                continue;
            };
            let value = self.value(value)?;
            let value = self.by_reference(&value)?;
            code.push_str(&format!(".with_header({}, {value})", quote(&name)));
        }
        Ok(code)
    }

    pub fn holds_response(&self, symbol: SymbolId, first: &Term) -> Option<bool> {
        let own = &self.project.files[self.file];
        let AstKind::VariableDeclarator(declarator) =
            own.semantic.symbol_declaration(symbol).kind()
        else {
            return None;
        };
        let declared = declarator.type_annotation.as_ref();
        let declared = declared.map(|own_type| own_type.span.source_text(own.source));
        match (declared, first.kind) {
            (None, Kind::Response) => Some(false),
            (None, Kind::MaybeResponse) => Some(true),
            (Some(declared), Kind::MaybeResponse | Kind::Response) => Some(
                ["null", "undefined"]
                    .iter()
                    .any(|own| declared.contains(own)),
            ),
            (Some(declared), _) if declared.contains("Response") => optional(first).map(|_| true),
            _ => None,
        }
    }

    pub fn kept_response(&mut self, place: &Term, value: &Term) -> Result<String> {
        match (place.kind, value.kind) {
            (Kind::Response, Kind::Response) => Ok(bare(&value.code).into()),
            (Kind::MaybeResponse, _) if let Some(value) = optional(value) => Ok(value),
            _ => stop("keeps a value in place of a response"),
        }
    }

    pub fn early_response(&mut self, own: &'a IfStatement<'a>) -> Result<Option<String>> {
        let ([Statement::ReturnStatement(early)], None) = (branch(&own.consequent), &own.alternate)
        else {
            return Ok(None);
        };
        let Some(response) = &early.argument else {
            return Ok(None);
        };
        if self.snippet(response) != self.snippet(&own.test)
            || !matches!(
                own.test.get_inner_expression(),
                Expression::Identifier(_) | Expression::StaticMemberExpression(_)
            )
        {
            return Ok(None);
        }
        let term = self.value(response)?;
        if term.kind != Kind::MaybeResponse || !self.mode.throws {
            return Ok(None);
        }
        if let Expression::Identifier(name) = response.get_inner_expression()
            && let Some(symbol) = self.symbol(name)
        {
            let nothing = Local::Term(Term::constant(Value::Null));
            self.locals.insert(symbol, nothing);
        }
        let name = match term.code.rsplit_once('.') {
            Some((_, name)) => name,
            None => &term.code,
        };
        Ok(Some(format!(
            "if let Some({name}) = {} {{\nreturn Ok({name});\n}}",
            term.code
        )))
    }

    pub fn without_response(&mut self, test: &Expression<'a>) {
        let Expression::BinaryExpression(binary) = test.get_inner_expression() else {
            return;
        };
        if binary.operator != BinaryOperator::Instanceof {
            return;
        }
        let Expression::Identifier(name) = binary.left.get_inner_expression() else {
            return;
        };
        let Some(symbol) = self.symbol(name) else {
            return;
        };
        if let Some(Local::Term(term)) = self.locals.get_mut(&symbol)
            && term.kind == Kind::Answer
            && term.constant.is_null()
        {
            *term = answered_value(term);
        }
    }

    pub fn answer_of(&mut self, value: &Term, response: Option<(String, Term)>) -> Result<String> {
        self.answers.has_values = true;
        let value = self.json_option(value, true)?;
        let value = match value
            .strip_prefix("Some(")
            .and_then(|own| own.strip_suffix(')'))
        {
            Some(inner) if is_whole(inner) => inner.to_string(),
            _ => value,
        };
        let code = format!("Answer::of({value})");
        let Some((key, response)) = response else {
            return Ok(self.leaf(code));
        };
        self.is_part(&key)?;
        let response = bare(&response.code);
        Ok(self.leaf(format!("{code}.and({response})")))
    }

    pub fn answer_list(&mut self, list: &ArrayExpression<'a>) -> Result<Option<String>> {
        let mut items = Vec::new();
        let mut response = None;
        for (at, item) in list.elements.iter().enumerate() {
            let Some(item) = item.as_expression() else {
                return Ok(None);
            };
            let term = self.value(item)?;
            match term.kind {
                Kind::MaybeResponse | Kind::Response if response.is_none() => {
                    response = Some((at.to_string(), term));
                    items.push("null".into());
                }
                Kind::Undefined => items.push("null".into()),
                _ => items.push(self.json(&term, false)?),
            }
        }
        let value = Term::new(format!("json!([{}])", items.join(", ")), Kind::Item);
        self.answer_of(&value, response).map(Some)
    }

    fn is_part(&mut self, key: &str) -> Result<()> {
        match self.answers.key.replace(key.into()) {
            Some(own) if own != key => stop("returns responses in different properties"),
            _ => Ok(()),
        }
    }

    pub fn returned_answer(&mut self, term: &Term) -> Result<String> {
        match term.kind {
            Kind::Answer => {
                match term.constant.as_str() {
                    Some(key) => self.is_part(key)?,
                    None => self.answers.is_whole = true,
                }
                self.answers.has_values = true;
                Ok(self.leaf(bare(&term.code)))
            }
            Kind::MaybeResponse | Kind::Response => {
                self.answers.is_whole = true;
                let code = bare(&term.code);
                Ok(self.leaf(match term.kind {
                    Kind::Response => format!("Answer::default().and({code})"),
                    _ => format!("Answer::of(Value::Null).and({code})"),
                }))
            }
            _ => {
                let has_values = self.answers.has_values;
                let code = self.answer_of(term, None)?;
                let is_empty = term.kind == Kind::Undefined
                    || term.kind == Kind::Constant && term.constant.is_null();
                self.answers.has_values = has_values || !is_empty;
                Ok(code)
            }
        }
    }
}
