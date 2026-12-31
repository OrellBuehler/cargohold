use oxc::{
    ast::ast::{
        ArrayExpression, ArrayExpressionElement, BinaryExpression, BinaryOperator,
        ConditionalExpression, Expression, LogicalExpression, LogicalOperator, ObjectExpression,
        ObjectPropertyKind, TemplateLiteral, UnaryOperator,
    },
    span::GetSpan,
};
use serde_json::Value;

use super::{
    COLLECTION_IN, HELPER, INFINITY, Kind, MAX_WORK, Nothing, Part, Result, Sink, TOO_MUCH_WORK,
    Term, Translator, big_ints,
    changes::is_field_data,
    conditions::Condition,
    counts::is_endless,
    dates::{certain, is_date},
    functions::{CIRCLE, MARK},
    intl::intl_name,
    is_empty_object, is_whole, limits,
    lost::NOTHING,
    maybe,
    members::{OPERATION_RESULT, is_answer},
    operations::{DATA, DOC},
    part, responses, sql,
    states::{has_state, is_state},
    stop, texts, waits,
};
use crate::{
    json,
    rust::{integer, json as json_code, quote},
};

pub enum Property<'e, 'a> {
    Computed(String, &'e Expression<'a>),
    Spread(&'e Expression<'a>),
    Value(String, &'e Expression<'a>),
}

fn known_number(name: &str) -> Option<&'static str> {
    Some(match name {
        "`Math.E`" => "std::f64::consts::E",
        "`Math.PI`" => "std::f64::consts::PI",
        "`Number.EPSILON`" => "f64::EPSILON",
        "`Number.MAX_SAFE_INTEGER`" => "9_007_199_254_740_991.0",
        "`Number.MAX_VALUE`" => "f64::MAX",
        "`Number.MIN_SAFE_INTEGER`" => "-9_007_199_254_740_991.0",
        "`Number.POSITIVE_INFINITY`" => INFINITY,
        _ => return None,
    })
}

const OPERATORS: &[&str] = &[
    r#""all""#,
    r#""contains""#,
    r#""equals""#,
    r#""exists""#,
    r#""greater_than""#,
    r#""greater_than_equal""#,
    r#""in""#,
    r#""less_than""#,
    r#""less_than_equal""#,
    r#""like""#,
    r#""not_equals""#,
    r#""not_in""#,
    r#""not_like""#,
];

pub fn is_only_for_need(code: &str) -> bool {
    const STEPS: [&str; 9] = [
        ")?",
        "&mut ",
        ";\n",
        ".delete(",
        ".rearrange",
        ".splice",
        ".take_first",
        ".take_last",
        "log::",
    ];
    waits(code) || code.contains([CIRCLE, MARK]) || STEPS.iter().any(|step| code.contains(step))
}

impl<'a> Translator<'_, 'a> {
    pub fn acts_on_need(&self, code: &str) -> bool {
        let acts = |own: &str| {
            has_state(own)
                || ["log::", "in_background("]
                    .iter()
                    .any(|step| own.contains(step))
        };
        is_only_for_need(code)
            || code.contains(HELPER)
                && self.functions.values().any(|own| {
                    code.contains(&own.name) && (acts(own.body()) || own.body().contains(HELPER))
                })
    }

    pub fn value(&mut self, expression: &Expression<'a>) -> Result<Term> {
        let term = self.any_value(expression)?;
        Ok(match term.kind == Kind::Undefined && !term.is_nothing() {
            true => Term::new(format!("{{\n{};\n{NOTHING}\n}}", term.code), Kind::Owned),
            false => term,
        })
    }

    pub fn any_value(&mut self, expression: &Expression<'a>) -> Result<Term> {
        let work = &self.project.work;
        work.set(work.get() + 1);
        if work.get() > MAX_WORK {
            return stop(TOO_MUCH_WORK);
        }
        if self.is_gap(expression) {
            return Ok(Term::new("unknown", Kind::Json));
        }
        let place = (self.file, expression.span(), self.state_now());
        let known = self.tried.get(&place).filter(|_| self.chosen.is_none());
        if let Some(known) = known.filter(|own| self.tries > 0 || own.is_err()) {
            return known.clone();
        }
        let value = self.value_of(expression);
        let value = value.map_err(|stop| self.placed(stop, expression));
        let value = value.map(|term| self.viewed(term, expression));
        let value = value.and_then(|term| self.with_count(term, expression));
        if self.chosen.is_none() && (self.tries > 0 || value.is_err()) {
            self.tried.insert(place, value.clone());
        }
        value
    }

    fn value_of(&mut self, expression: &Expression<'a>) -> Result<Term> {
        if let Some(target) = self.begun(expression)? {
            return self.present(&target);
        }
        if let Some(constant) = json::literal(expression) {
            return Ok(Term::constant(constant));
        }
        match part(expression) {
            Some(Part::Call(call)) => return self.call(call),
            Some(Part::Static(member)) => {
                if member.property.name == "value"
                    && let Some(Part::Call(next)) = part(&member.object)
                    && let Some(Part::Static(callee)) = part(&next.callee)
                    && callee.property.name == "next"
                    && next.arguments.is_empty()
                {
                    let list = self.value(&callee.object)?;
                    let list = self.reference(&list)?;
                    return Ok(Term::new(format!("{list}.at(0)"), Kind::Owned));
                }
                if self.snippet(expression) == "`process.env`" {
                    return Ok(Term::place("env", Kind::Environment));
                }
                if self.is_global(&member.object)
                    && let Some(code) = known_number(&self.snippet(expression))
                {
                    return Ok(Term::new(code, Kind::Number));
                }
                if let Some(term) = self.zod_constant(member) {
                    return Ok(term);
                }
                if let Some(term) = self.environment_part(member)? {
                    return Ok(term);
                }
                if let Some(term) = self.module_part(member)? {
                    return Ok(term);
                }
                let object = match part(&member.object) {
                    Some(Part::Static(inner)) if self.is_failed_result(inner) => {
                        let result = self.object_of(&inner.object)?;
                        self.member(&result, inner.property.name.as_str())?
                    }
                    _ => self.object_of(&member.object)?,
                };
                let term = self.member(&object, member.property.name.as_str())?;
                if self.is_failed_result(member) && matches!(term.kind, Kind::Json | Kind::Owned) {
                    let code = format!("error_from({})", self.by_reference(&term)?);
                    return Ok(Term::new(code, Kind::Error));
                }
                return Ok(self.at_present(term));
            }
            Some(Part::Computed(member)) => {
                let object = self.object_of(&member.object)?;
                if object.kind == Kind::Sessions {
                    return self.session(&object, &member.expression);
                }
                let key = self.value(&member.expression)?;
                return self.computed(&object, &key);
            }
            None => {}
        }
        match expression.get_inner_expression() {
            Expression::Identifier(identifier) => self.identifier(identifier),
            Expression::ThisExpression(_) => match self.owner.clone() {
                Some(owner) => self.known_part(owner.clone(), "this".into(), &owner),
                None => stop("uses `this`"),
            },
            Expression::TemplateLiteral(template) => self.template(template),
            Expression::TaggedTemplateExpression(own) => match self.sql_template(own)? {
                Some(sql) => Ok(sql),
                None => stop(format!("uses {}", self.snippet(expression))),
            },
            Expression::LogicalExpression(logical) => self.logical(logical),
            Expression::ConditionalExpression(conditional) => self.conditional(conditional),
            Expression::BinaryExpression(binary) => match self.comparison(binary)? {
                Some(condition) => Ok(boolean(condition.into_code())),
                None => self.arithmetic(binary),
            },
            Expression::BigIntLiteral(own) => self.big_int_literal(own.value.as_str()),
            Expression::UnaryExpression(unary)
                if unary.operator != UnaryOperator::LogicalNot
                    && let Ok(term) = self.try_out(|own| own.value(&unary.argument))
                    && term.kind == Kind::BigInt =>
            {
                self.big_unary(unary.operator, &term)
            }
            Expression::UnaryExpression(unary) => match unary.operator {
                UnaryOperator::LogicalNot => Ok(boolean(self.condition(expression)?.into_code())),
                UnaryOperator::UnaryNegation => {
                    let term = self.value(&unary.argument)?;
                    let number = self.number(&term)?;
                    Ok(Term::new(format!("(-{number})"), Kind::Number))
                }
                UnaryOperator::UnaryPlus => {
                    let term = self.value(&unary.argument)?;
                    Ok(Term::new(self.number(&term)?, Kind::Number))
                }
                UnaryOperator::Typeof => {
                    self.check_gap_kind(&unary.argument)?;
                    let term = self.value(&unary.argument)?;
                    if term.kind == Kind::Error {
                        return Ok(Term::constant("object".into()));
                    }
                    let code = self.reference(&term)?;
                    Ok(Term::new(format!("{code}.type_of()"), Kind::Text))
                }
                _ => stop(format!("uses {}", self.snippet(expression))),
            },
            inner @ (Expression::ArrayExpression(_) | Expression::ObjectExpression(_))
                if let Some(value) = self.literal(inner.span()) =>
            {
                self.known_part(value.clone(), self.snippet(expression), &value)
            }
            Expression::ObjectExpression(object) => self.object(object),
            Expression::ArrayExpression(array) => self.array(array),
            Expression::NewExpression(new) => {
                if let Some(term) = self.sleep(new)? {
                    return Ok(term);
                }
                let first = new
                    .arguments
                    .first()
                    .and_then(|first| first.as_expression());
                if let Some(name) = intl_name(&new.callee) {
                    return self.intl(name, &new.arguments);
                }
                if self.is_stripe(self.file, &new.callee) {
                    return self.new_stripe(new);
                }
                let name = self.snippet(&new.callee);
                if let Some(term) = self.new_collection(&name, first)? {
                    return Ok(term);
                }
                match (name.as_str(), first) {
                    ("`Array`", None) if new.arguments.is_empty() => {
                        Ok(Term::constant(Value::Array(Vec::new())))
                    }
                    ("`Array`", Some(first)) if new.arguments.len() == 1 => {
                        match self.object_function("Array", &[first])? {
                            Some(term) => Ok(term),
                            None => stop("creates a list of a computed length"),
                        }
                    }
                    ("`AbortController`", None) => Ok(limits::new_controller()),
                    ("`Date`", _) => self.date(new),
                    ("`Uint8Array`", Some(first)) if new.arguments.len() == 1 => {
                        match self.value(first)? {
                            term if term.kind == Kind::Raw => Ok(term),
                            _ => stop("creates a list of bytes"),
                        }
                    }
                    ("`RegExp`", _) => self.new_pattern(new),
                    ("`URLSearchParams`", None) if new.arguments.is_empty() => {
                        Ok(Term::new("SearchParams::default()", Kind::Params))
                    }
                    ("`URLSearchParams`", Some(first)) => {
                        let term = self.value(first)?;
                        let code = self.by_reference(&term)?;
                        Ok(Term::new(format!("search_params({code})"), Kind::Params))
                    }
                    _ => match self.new_web_value(new)? {
                        Some(term) => Ok(term),
                        None if self.makes_error(&new.callee) => {
                            Ok(Term::new(self.error(expression)?, Kind::Error))
                        }
                        None => stop(format!("creates {}", self.snippet(expression))),
                    },
                }
            }
            Expression::RegExpLiteral(literal) => {
                let pattern = literal.regex.pattern.text.as_str();
                texts::pattern(pattern, &literal.regex.flags.to_string())
            }
            Expression::AwaitExpression(awaited) => self.awaited(&awaited.argument),
            Expression::ArrowFunctionExpression(_) | Expression::FunctionExpression(_) => {
                stop("contains a function")
            }
            _ => stop(format!("uses {}", self.snippet(expression))),
        }
    }

    pub fn object_of(&mut self, expression: &Expression<'a>) -> Result<Term> {
        if let Expression::LogicalExpression(logical) = expression.get_inner_expression()
            && logical.operator != LogicalOperator::And
            && is_empty_object(&logical.right)
        {
            let left = self.value(&logical.left)?;
            if matches!(left.kind, Kind::Json | Kind::Owned | Kind::Optional) {
                return Ok(left);
            }
        }
        self.value(expression)
    }

    fn spread_of(&mut self, expression: &Expression<'a>) -> Result<Term> {
        let term = self.object_of(expression)?;
        Ok(match term.kind {
            Kind::Context => Term::new(format!("{}.to_document()", term.code), Kind::Document),
            Kind::Fields(OPERATION_RESULT) => Term::place(DOC, Kind::Optional),
            _ => term,
        })
    }

    fn array(&mut self, array: &ArrayExpression<'a>) -> Result<Term> {
        let values = array.elements.iter().filter_map(|own| own.as_expression());
        self.check_parts(&values.collect::<Vec<_>>())?;
        let is_pair = self
            .project
            .pairs
            .borrow()
            .contains(&(self.file, array.node_id()));
        if is_pair
            && let [Some(name), Some(value)] = [0, 1].map(|at| array.elements[at].as_expression())
        {
            let (name, value) = (self.value(name)?, self.value(value)?);
            let (name, value) = (self.by_reference(&name)?, self.by_reference(&value)?);
            return Ok(Term::new(format!("pair({name}, {value})"), Kind::Item));
        }
        let mut lists = Vec::new();
        let mut items = Vec::new();
        let list = |items: &mut Vec<String>| format!("json!([{}])", items.split_off(0).join(", "));
        for element in &array.elements {
            match element {
                ArrayExpressionElement::SpreadElement(spread) => {
                    if !items.is_empty() {
                        lists.push(format!("Some({})", list(&mut items)));
                    }
                    let term = self.value(&spread.argument)?;
                    let term = self.listed(&term);
                    if array.elements.len() == 1 && term.kind == Kind::Item && !term.is_place {
                        return Ok(term);
                    }
                    lists.push(self.json_option(&term, false)?);
                }
                element => {
                    let Some(element) = element.as_expression() else {
                        return stop("has an unknown list item");
                    };
                    let term = self.value(element)?;
                    items.push(match term.kind {
                        Kind::Undefined => "null".into(),
                        _ => self.json(&term, false)?,
                    });
                }
            }
        }
        if lists.is_empty() {
            return Ok(Term::new(list(&mut items), Kind::Item));
        }
        if !items.is_empty() {
            lists.push(format!("Some({})", list(&mut items)));
        }
        let code = format!("join_lists([{}])", lists.join(", "));
        Ok(Term::new(code, Kind::Item))
    }

    pub fn computed(&mut self, object: &Term, key: &Term) -> Result<Term> {
        if object.kind == Kind::Answer {
            let is_response = matches!(&object.constant, Value::String(own)
                if *own == constant_text(&key.constant));
            return match is_response {
                true => self.member(object, &constant_text(&key.constant)),
                false => self.computed(&responses::answered_value(object), key),
            };
        }
        match (key.kind, &key.constant) {
            _ if object.kind == Kind::Tables => {
                let name = self.by_reference(key)?;
                let code = format!("table_exists(&{}, {name})", object.code);
                Ok(Term::new(code, Kind::Table))
            }
            _ if object.kind == Kind::Collections => {
                let slug = self.by_reference(key)?;
                let slug = match key.kind {
                    Kind::Constant | Kind::Text => slug,
                    _ => self.name_text(key)?,
                };
                Ok(Term::new(
                    format!("{}.collection({slug})", object.code),
                    Kind::Fields(COLLECTION_IN),
                ))
            }
            (Kind::Constant, Value::Number(index))
                if index.is_u64() && object.kind == Kind::Documents =>
            {
                let method = match (object.is_place, index.as_u64()) {
                    (true, Some(0)) => "first()".into(),
                    (true, _) => format!("get({index})"),
                    (false, Some(0)) => "into_iter().next()".into(),
                    (false, _) => format!("into_iter().nth({index})"),
                };
                Ok(Term::new(
                    format!("{}.{method}", object.code),
                    Kind::Optional,
                ))
            }
            (Kind::Constant, Value::Number(index))
                if index.is_u64() && object.constant.is_array() =>
            {
                let index = index.as_u64().unwrap_or_default() as usize;
                Ok(match object.constant.get(index) {
                    Some(value) => Term::constant(value.clone()),
                    None => Term::undefined(),
                })
            }
            (Kind::Constant, Value::String(key)) => self.member(object, key),
            _ if object.kind == Kind::Data => match self.choice(object, key)? {
                Some(choice) => Ok(choice),
                None => stop(format!("uses `{}`", object.code)),
            },
            (Kind::Constant, Value::Number(index))
                if index.is_u64()
                    && (matches!(object.kind, Kind::Header | Kind::Scalar | Kind::Text)
                        || object.constant.is_string()) =>
            {
                let text = self.reference(object)?;
                Ok(Term::new(format!("{text}.at({index})"), Kind::Owned))
            }
            (Kind::Constant, Value::Number(index))
                if index.is_u64()
                    && matches!(
                        object.kind,
                        Kind::Found
                            | Kind::Json
                            | Kind::Owned
                            | Kind::Item
                            | Kind::Object
                            | Kind::Optional
                    ) =>
            {
                Ok(Term {
                    is_place: object.is_place,
                    ..Term::new(format!("{}.prop({index})", object.code), Kind::Json)
                })
            }
            _ => self.dynamic(object, key),
        }
    }

    fn dynamic(&mut self, object: &Term, key: &Term) -> Result<Term> {
        if object.kind == Kind::Environment {
            let name = self.text(key)?;
            return Ok(Term::new(format!("env::var({name}).ok()"), Kind::Scalar));
        }
        if object.kind == Kind::Raw {
            let bytes = self.by_reference(&Term::place(&*object.code, Kind::Document))?;
            let at = self.by_reference(key)?;
            return Ok(Term::new(format!("byte_at({bytes}, {at})"), Kind::Owned));
        }
        let term_kind = key.kind;
        if object.kind == Kind::Documents && object.is_place && key.kind == Kind::Integer {
            let code = format!("{}.get({} as usize)", object.code, key.code);
            return Ok(Term::new(code, Kind::Optional));
        }
        if object.kind == Kind::Documents && object.is_place {
            if bare(&key.code) == format!("({}.len() as f64) - 1.0", object.code) {
                return Ok(Term::new(format!("{}.last()", object.code), Kind::Optional));
            }
            let list = Term::new(self.json_option(object, true)?, Kind::Owned);
            return Ok(Term {
                code: format!("{}.cloned()", self.dynamic(&list, key)?.code),
                kind: Kind::Owned,
                ..list
            });
        }
        let key = match key.kind {
            Kind::Integer if !key.code.ends_with(".len()") => key.code.clone(),
            Kind::Number => bare(&key.code).into(),
            _ => self.name_text(key)?,
        };
        match object.kind {
            Kind::Constant | Kind::Header | Kind::Scalar | Kind::Text
                if (object.kind != Kind::Constant || object.constant.is_string())
                    && matches!(term_kind, Kind::Integer | Kind::Number) =>
            {
                let text = self.reference(object)?;
                Ok(Term::new(
                    format!("{text}.to_json().prop({key}).cloned()"),
                    Kind::Owned,
                ))
            }
            Kind::Constant if object.constant.is_object() || object.constant.is_array() => {
                let object = self.reference(object)?;
                Ok(Term::new(
                    format!("{object}.prop({key}).cloned()"),
                    Kind::Owned,
                ))
            }
            Kind::Context => Ok(Term::new(
                format!("{}.get({key})", object.code),
                Kind::Owned,
            )),
            Kind::Document
            | Kind::Item
            | Kind::Json
            | Kind::Object
            | Kind::Optional
            | Kind::Owned => Ok(Term::new(
                format!("{}.prop({key})", object.code),
                Kind::Json,
            )),
            _ => stop("reads a property by a computed name"),
        }
    }

    fn template(&mut self, template: &TemplateLiteral<'a>) -> Result<Term> {
        let mut parts = Vec::new();
        for (at, quasi) in template.quasis.iter().enumerate() {
            let Some(text) = quasi.value.cooked.as_ref().and_then(|text| text.as_str()) else {
                return stop("has an unclear text");
            };
            parts.push(Term::constant(text.into()));
            if let Some(expression) = template.expressions.get(at) {
                parts.push(self.value(expression)?);
            }
        }
        self.concat(&parts)
    }

    pub fn concat(&mut self, parts: &[Term]) -> Result<Term> {
        let mut format = String::new();
        let mut arguments = Vec::new();
        for part in parts {
            if matches!(part.kind, Kind::Date | Kind::Dated | Kind::MaybeDate(_)) {
                return stop("writes a date as a text");
            }
            if part.kind == Kind::Constant || part.kind == Kind::BigInt && !part.constant.is_null()
            {
                let text = constant_text(&part.constant);
                format.push_str(&text.replace('{', "{{").replace('}', "}}"));
                continue;
            }
            if let Some((own, rest)) = formatted(&part.code) {
                format.push_str(own);
                arguments.push(rest.into());
                continue;
            }
            format.push_str("{}");
            arguments.push(match part.kind {
                Kind::Text => part.code.trim_end_matches(".to_string()").into(),
                Kind::BigInt | Kind::Error | Kind::Integer | Kind::Link | Kind::Params => {
                    part.code.clone()
                }
                Kind::Failure | Kind::SchemaError => self.text(part)?,
                _ => format!("{}.to_text()", self.reference(part)?),
            });
        }
        if format == "{}" {
            let needs_text = |part: &Term| {
                matches!(
                    part.kind,
                    Kind::BigInt | Kind::Error | Kind::Integer | Kind::Link | Kind::Params
                ) || part.kind == Kind::Text && part.code.ends_with(".to_string()")
            };
            let end = if parts.iter().any(needs_text) {
                ".to_string()"
            } else {
                ""
            };
            return Ok(Term::new(arguments.concat() + end, Kind::Text));
        }
        Ok(match arguments.is_empty() {
            true => Term::constant(format.replace("{{", "{").replace("}}", "}").into()),
            false => Term::new(
                format!("format!({}, {})", quote(&format), arguments.join(", ")),
                Kind::Text,
            ),
        })
    }

    fn logical(&mut self, logical: &LogicalExpression<'a>) -> Result<Term> {
        let is_or = logical.operator == LogicalOperator::Or;
        if logical.operator != LogicalOperator::Coalesce
            && self.gives_boolean(&logical.left, is_or)
            && self.is_boolean(&logical.right)
        {
            let left = self.condition(&logical.left)?;
            let right = self.condition(&logical.right)?;
            return Ok(boolean(
                match logical.operator {
                    LogicalOperator::And => left.and(right),
                    _ => left.or(right),
                }
                .into_code(),
            ));
        }
        let left = self.value(&logical.left)?;
        if left.kind == Kind::Choice && logical.operator != LogicalOperator::And {
            let right = self.value(&logical.right)?;
            let is_nothing =
                right.is_nothing() || right.kind == Kind::Constant && right.constant.is_null();
            if is_nothing {
                return Ok(left);
            }
            return match self.with_other(&left, &right) {
                Some(choice) => Ok(choice),
                None => stop("uses a function or an object chosen by a name"),
            };
        }
        if left.kind == Kind::MaybeResponse && logical.operator != LogicalOperator::And {
            let right = self.value(&logical.right)?;
            return self.other_response(&left, &right);
        }
        if matches!(
            left.kind,
            Kind::MaybeDate(_)
                | Kind::MaybeDrizzle
                | Kind::MaybeMap
                | Kind::MaybeSet
                | Kind::MaybeSql
                | Kind::MaybeTransaction
        ) && logical.operator != LogicalOperator::And
        {
            let right = self.value(&logical.right)?;
            return match maybe::first_of(&left, &right) {
                Some(term) => Ok(term),
                None if is_date(&left) => {
                    let left = texts::date_value(&left);
                    self.when_needed(logical.operator, &left, &right)
                }
                None => stop("chooses between the database and a value"),
            };
        }
        if let Some(test) = self.headers_test(&left) {
            if logical.operator != LogicalOperator::And {
                return stop("chooses other headers for a copied request");
            }
            let right = self.value(&logical.right)?;
            let (test, right) = (test.into_code(), self.json_option(&right, false)?);
            let code = format!("(if {test} {{ {} }} else {{ None }})", bare(&right));
            return Ok(Term::new(code, Kind::Owned));
        }
        let known = match logical.operator {
            LogicalOperator::Coalesce => match left.kind {
                Kind::Undefined => Some(true),
                Kind::Constant => Some(left.constant.is_null()),
                Kind::Text
                | Kind::BigInt
                | Kind::Number
                | Kind::Bool
                | Kind::Date
                | Kind::Document
                | Kind::Object
                | Kind::Cms
                | Kind::Database
                | Kind::Drizzle
                | Kind::Fetched
                | Kind::Raw
                | Kind::Request
                | Kind::Sql
                | Kind::Response => Some(false),
                _ => None,
            },
            LogicalOperator::And => self.truthy(&left)?.as_constant(),
            LogicalOperator::Or => self.truthy(&left)?.as_constant().map(|value| !value),
        };
        match known {
            Some(true) => return self.value(&logical.right),
            Some(false) => return Ok(left),
            None => {}
        }
        let right = self.value(&logical.right)?;
        if logical.operator == LogicalOperator::And
            && !is_date(&right)
            && let Some(second) = maybe::optional(&right)
        {
            let test = self.truthy(&left)?.into_code();
            let nothing = Term::undefined();
            if left.code == right.code {
                return Ok(right);
            }
            if let Some(session) = sql::session_of(&test, &right, &nothing) {
                return Ok(session);
            }
            if let Some((_, _, kind)) = maybe::either(&right, &nothing) {
                let code = format!("(if {test} {{ {second} }} else {{ None }})");
                return Ok(Term::new(code, kind));
            }
        }
        if let (Kind::Enumeration(left_name, true), Kind::Enumeration(name, false)) =
            (left.kind, right.kind)
            && left_name == name
            && logical.operator != LogicalOperator::And
        {
            return Ok(Term::new(
                format!("{}.unwrap_or_else(|| {})", left.code, right.code),
                right.kind,
            ));
        }
        if is_endless(&right.code) && logical.operator != LogicalOperator::And {
            if self.acts_on_need(&left.code) {
                return stop("uses `Infinity` as a value");
            }
            let test = match logical.operator {
                LogicalOperator::Or => self.truthy(&left)?,
                _ => Condition::new(format!("{}.is_nullish()", self.reference(&left)?)).negate(),
            };
            let code = format!(
                "(if {} {{ {} }} else {{ {} }})",
                test.into_code(),
                self.number(&left)?,
                bare(&right.code)
            );
            return Ok(Term::new(code, Kind::Number));
        }
        if self.acts_on_need(&right.code) {
            return self.when_needed(logical.operator, &left, &right);
        }
        let method = match logical.operator {
            LogicalOperator::Or => "truthy_or",
            LogicalOperator::And => "truthy_and",
            LogicalOperator::Coalesce => "defined_or",
        };
        let left = self.reference(&left)?;
        let right = self.by_reference(&right)?;
        Ok(Term::new(format!("{left}.{method}({right})"), Kind::Owned))
    }

    pub fn when_needed(
        &mut self,
        operator: LogicalOperator,
        left: &Term,
        right: &Term,
    ) -> Result<Term> {
        let left = self.json_option(left, false)?;
        let right = self.json_option(right, false)?;
        let (left, right) = (bare(&left), bare(&right));
        let arms = match operator {
            LogicalOperator::And => {
                format!("value if value.is_truthy() => {right},\nvalue => value")
            }
            LogicalOperator::Coalesce => {
                format!("value if !value.is_nullish() => value,\n_ => {right}")
            }
            LogicalOperator::Or => {
                format!("value if value.is_truthy() => value,\n_ => {right}")
            }
        };
        let code = format!("(match {left} {{\n{arms},\n}})");
        Ok(Term::new(code, Kind::Owned))
    }

    fn conditional(&mut self, conditional: &ConditionalExpression<'a>) -> Result<Term> {
        if self.is_boolean(&conditional.consequent) && self.is_boolean(&conditional.alternate) {
            let test = self.condition(&conditional.test)?;
            let yes = self.condition(&conditional.consequent)?;
            let no = self.condition(&conditional.alternate)?;
            let code = format!(
                "(if {} {{ {} }} else {{ {} }})",
                test.into_code(),
                yes.into_code(),
                no.into_code()
            );
            return Ok(boolean(code));
        }
        let test = self.condition(&conditional.test)?;
        if let Some(test) = test.as_constant() {
            return self.value(match test {
                true => &conditional.consequent,
                false => &conditional.alternate,
            });
        }
        let test = test.into_code();
        let yes = self.value(&conditional.consequent)?;
        let no = self.value(&conditional.alternate)?;
        self.choose(&test, yes, no)
    }

    pub fn choose(&mut self, test: &str, yes: Term, no: Term) -> Result<Term> {
        if yes.kind == Kind::Error && no.kind == Kind::Error {
            let [yes, no] = [yes, no].map(|own| match own.is_place {
                true => format!("{}.rethrown()", own.code),
                false => own.code,
            });
            let code = format!("if {test} {{\n{yes}\n}} else {{\n{no}\n}}");
            return Ok(Term::new(code, Kind::Error));
        }
        if let Some(choice) = self.either(test, &yes, &no) {
            return Ok(choice);
        }
        if let Some(session) = sql::session_of(test, &yes, &no) {
            return Ok(session);
        }
        let is_text = |term: &Term| term.kind == Kind::Text || term.constant.is_string();
        let (yes, no, kind) = if yes.kind == Kind::Response && no.kind == Kind::Response {
            (yes.code, no.code, Kind::Response)
        } else if [yes.kind, no.kind]
            .iter()
            .any(|kind| matches!(kind, Kind::MaybeResponse | Kind::Response))
        {
            let (Some(yes), Some(no)) = (responses::optional(&yes), responses::optional(&no))
            else {
                return stop("chooses between a response and a value");
            };
            (yes, no, Kind::MaybeResponse)
        } else if let Some(sides) = maybe::either(&yes, &no) {
            sides
        } else if yes.kind == no.kind && yes.kind == Kind::Request {
            let own = |term: Term| match term.is_place {
                true => format!("{}.clone()", term.code),
                false => term.code,
            };
            (own(yes), own(no), Kind::Request)
        } else if yes.kind == no.kind && matches!(yes.kind, Kind::BigInt | Kind::Date) {
            (yes.code, no.code, yes.kind)
        } else if is_endless(&yes.code) || is_endless(&no.code) {
            let is_number = |term: &Term| {
                matches!(term.kind, Kind::Integer | Kind::Number) || term.constant.is_number()
            };
            if !is_number(&yes) || !is_number(&no) {
                return stop("uses `Infinity` as a value");
            }
            (self.number(&yes)?, self.number(&no)?, Kind::Number)
        } else if yes.constant.is_string() && no.constant.is_string() {
            (
                constant_code(&yes.constant),
                constant_code(&no.constant),
                Kind::Text,
            )
        } else if is_text(&yes) && is_text(&no) {
            (self.text(&yes)?, self.text(&no)?, Kind::Text)
        } else {
            (
                self.json_option(&yes, false)?,
                self.json_option(&no, false)?,
                Kind::Owned,
            )
        };
        Ok(Term::new(
            match bare(&no) {
                inner if inner.starts_with("if ") && inner.ends_with('}') => {
                    format!("(if {test} {{ {} }} else {inner})", bare(&yes))
                }
                inner => format!("(if {test} {{ {} }} else {{ {inner} }})", bare(&yes)),
            },
            kind,
        ))
    }

    fn arithmetic(&mut self, binary: &BinaryExpression<'a>) -> Result<Term> {
        let left = self.value(&binary.left)?;
        let right = self.value(&binary.right)?;
        let is_number = |term: &Term| {
            matches!(term.kind, Kind::Integer | Kind::Number) || term.constant.is_number()
        };
        let is_text = |term: &Term| {
            term.kind == Kind::Text || term.kind == Kind::Constant && term.constant.is_string()
        };
        let is_big = left.kind == Kind::BigInt || right.kind == Kind::BigInt;
        match binary.operator {
            BinaryOperator::Addition if [&left, &right].into_iter().any(is_date) => {
                stop("writes a date as a text")
            }
            BinaryOperator::Addition if is_text(&left) || is_text(&right) => {
                self.concat(&[left, right])
            }
            operator if is_big => self.big_arithmetic(operator, &left, &right),
            BinaryOperator::Addition if !is_number(&left) || !is_number(&right) => {
                let (left, right) = (self.by_reference(&left)?, self.by_reference(&right)?);
                Ok(Term::new(format!("add({left}, {right})"), Kind::Item))
            }
            BinaryOperator::Addition
            | BinaryOperator::Subtraction
            | BinaryOperator::Multiplication
            | BinaryOperator::Division
            | BinaryOperator::Remainder => {
                let (left, right) = (self.number(&left)?, self.number(&right)?);
                Ok(Term::new(
                    format!("({left} {} {right})", binary.operator.as_str()),
                    Kind::Number,
                ))
            }
            BinaryOperator::Exponential => {
                let (left, right) = (self.number(&left)?, self.number(&right)?);
                Ok(Term::new(
                    format!("f64::powf({}, {})", bare(&left), bare(&right)),
                    Kind::Number,
                ))
            }
            operator if operator.is_bitwise() => self.bitwise(operator, &left, &right),
            _ => stop(format!("uses {}", self.snippet(binary))),
        }
    }

    pub fn bitwise(&mut self, operator: BinaryOperator, left: &Term, right: &Term) -> Result<Term> {
        use BinaryOperator::{BitwiseOR, BitwiseXOR, ShiftLeft, ShiftRight, ShiftRightZeroFill};
        let shifts = matches!(operator, ShiftLeft | ShiftRight | ShiftRightZeroFill);
        let known = right.constant.as_i64().filter(|number| *number >= 0);
        let known = known.and_then(|number| i32::try_from(number).ok());
        let mut number = |term: &Term| Ok(format!("to_int32({})", self.by_reference(term)?));
        let left = number(left)?;
        let right = match known {
            Some(0) if shifts || matches!(operator, BitwiseOR | BitwiseXOR) => {
                let end = if operator == ShiftRightZeroFill {
                    " as u32"
                } else {
                    ""
                };
                return Ok(Term::new(format!("f64::from({left}{end})"), Kind::Number));
            }
            Some(number) => number.to_string(),
            None if shifts => format!("{} as u32", number(right)?),
            None => number(right)?,
        };
        let code = match operator {
            ShiftLeft => format!("{left}.wrapping_shl({right})"),
            ShiftRight => format!("{left}.wrapping_shr({right})"),
            ShiftRightZeroFill => format!("({left} as u32).wrapping_shr({right})"),
            _ => format!("{left} {} {right}", operator.as_str()),
        };
        Ok(Term::new(format!("f64::from({code})"), Kind::Number))
    }

    pub fn properties<'e>(
        &mut self,
        object: &'e ObjectExpression<'a>,
    ) -> Result<Vec<Property<'e, 'a>>> {
        let properties = self.all_properties(object)?;
        let is_computed = |property: &Property| matches!(property, Property::Computed(..));
        match properties.iter().any(is_computed) {
            true => stop("has a computed key"),
            false => Ok(properties),
        }
    }

    fn all_properties<'e>(
        &mut self,
        object: &'e ObjectExpression<'a>,
    ) -> Result<Vec<Property<'e, 'a>>> {
        let mut properties = Vec::new();
        for property in &object.properties {
            match property {
                ObjectPropertyKind::SpreadProperty(spread) => {
                    match spread.argument.get_inner_expression() {
                        Expression::ObjectExpression(own) => {
                            properties.extend(self.all_properties(own)?);
                        }
                        _ => properties.push(Property::Spread(&spread.argument)),
                    }
                }
                ObjectPropertyKind::ObjectProperty(property) => {
                    let key = match json::key(&property.key) {
                        Some(key) => key,
                        None => {
                            let Some(key) = property.key.as_expression() else {
                                return stop("has a computed key");
                            };
                            let term = self.value(key)?;
                            match (term.kind, &term.constant) {
                                (Kind::Constant, Value::String(key)) => key.clone(),
                                _ => {
                                    let key = self.name_text(&term)?;
                                    properties.push(Property::Computed(key, &property.value));
                                    continue;
                                }
                            }
                        }
                    };
                    properties.push(Property::Value(key, &property.value));
                }
                ObjectPropertyKind::MethodProperty(_) => return stop("contains a function"),
            }
        }
        Ok(properties)
    }

    pub fn object(&mut self, object: &ObjectExpression<'a>) -> Result<Term> {
        if let Some(request) = self.request_object(object)? {
            return Ok(request);
        }
        match self.object_parts(object)? {
            (term, None) => Ok(term),
            _ => stop(responses::RESPONSE_AS_VALUE),
        }
    }

    pub fn object_parts(
        &mut self,
        object: &ObjectExpression<'a>,
    ) -> Result<(Term, Option<(String, Term)>)> {
        let mut response = None;
        let properties = self.all_properties(object)?;
        let values = properties.iter().map(|own| match own {
            Property::Computed(_, value) | Property::Spread(value) | Property::Value(_, value) => {
                *value
            }
        });
        self.check_parts(&values.collect::<Vec<_>>())?;
        let mut terms = Vec::new();
        let mut constant = Some(serde_json::Map::new());
        for property in &properties {
            let (key, term) = match property {
                Property::Computed(key, value) => (Some(key.clone()), self.value(value)?),
                Property::Spread(value) => (None, self.spread_of(value)?),
                Property::Value(key, value) => (Some(quote(key)), self.value(value)?),
            };
            if let (Property::Value(key, _), Kind::MaybeResponse | Kind::Response) =
                (property, term.kind)
            {
                if response.replace((key.clone(), term)).is_some() {
                    return stop("uses a response as a value");
                }
                continue;
            }
            constant = match (constant, property, term.kind) {
                (Some(mut all), Property::Value(key, _), Kind::Constant) => {
                    all.insert(key.clone(), term.constant.clone());
                    Some(all)
                }
                _ => None,
            };
            terms.push((key, term));
        }
        if let Some(constant) = constant {
            return Ok((Term::constant(constant.into()), response));
        }
        let is_constraint = terms.iter().all(|(key, _)| {
            let key = key.as_deref();
            key.is_some_and(|key| OPERATORS.contains(&key))
        });
        let mut code = String::from("Document::new()");
        for (at, (key, term)) in terms.iter().enumerate() {
            match key {
                Some(key) => {
                    let can_be_missing = matches!(
                        term.kind,
                        Kind::Json | Kind::Optional | Kind::Owned | Kind::Scalar
                    );
                    let value = match can_be_missing && is_constraint {
                        true => format!("{}.or_null()", self.reference(term)?),
                        false => self.by_reference(term)?,
                    };
                    code.push_str(&format!(".with({key}, {value})"));
                }
                None if at == 0 && term.kind == Kind::Document => {
                    let is_used = terms[1..]
                        .iter()
                        .any(|(_, other)| other.code.contains(&term.code))
                        || self.given.contains_key(&term.code)
                        || self.mode.copied.contains(&term.code);
                    code = match is_used {
                        true => format!("{}.clone()", term.code),
                        false => term.code.clone(),
                    };
                }
                None => {
                    let names = match properties[at] {
                        Property::Spread(own) => self.missing_names(own),
                        _ => Vec::new(),
                    };
                    let is_replaced = |name: &String| {
                        terms[..at].iter().any(|(key, _)| {
                            key.as_ref()
                                .is_none_or(|key| !key.starts_with('"') || *key == quote(name))
                        })
                    };
                    let names: Vec<_> = names.into_iter().filter(is_replaced).collect();
                    code.push_str(&self.with_all(term, &names)?);
                }
            }
        }
        Ok((Term::new(code, Kind::Document), response))
    }

    pub fn with_all(&mut self, term: &Term, missing: &[String]) -> Result<String> {
        let value = self.by_reference(term)?;
        Ok(match missing.is_empty() {
            true => format!(".with_all({value})"),
            false => {
                let names: Vec<_> = missing.iter().map(|name| quote(name)).collect();
                format!(".with_all_of({value}, &[{}])", names.join(", "))
            }
        })
    }

    pub fn number(&mut self, term: &Term) -> Result<String> {
        if self.is_optional_date(term) {
            return Ok(self.date_of(term).code);
        }
        match (term.kind, &term.constant) {
            (Kind::Constant, Value::Number(number)) => {
                let number = number.as_f64().unwrap_or_default();
                Ok(match number.fract() == 0.0 {
                    true => format!("{number:.1}"),
                    false => number.to_string(),
                })
            }
            (Kind::Date | Kind::Number, _) => Ok(term.code.clone()),
            (Kind::MaybeDate(Nothing::Null), _) => Ok(format!("{}.unwrap_or_default()", term.code)),
            (Kind::MaybeDate(_), _) => Ok(certain(term).code),
            (Kind::Integer, _) => Ok(format!("({} as f64)", term.code)),
            _ => match term.code.strip_prefix("add(") {
                Some(parts) if parts.strip_suffix(')').is_some_and(is_whole) => {
                    Ok(format!("sum_of({parts}"))
                }
                _ => Ok(format!("{}.to_number()", self.reference(term)?)),
            },
        }
    }

    pub fn text(&mut self, term: &Term) -> Result<String> {
        Ok(match (term.kind, &term.constant) {
            (Kind::BigInt, _) => big_ints::text(term),
            (Kind::Date | Kind::Dated | Kind::MaybeDate(_), _) => {
                return stop("writes a date as a text");
            }
            (Kind::Error, _) => format!("{}.to_string()", term.code),
            (Kind::Failure | Kind::SchemaError, _) => format!("{}.error_text()", term.code),
            (Kind::Constant, value) => format!("{}.to_string()", quote(&constant_text(value))),
            (Kind::Text, _) if is_owned_text(&term.code) => term.code.clone(),
            (Kind::Integer | Kind::Link | Kind::Params, _) => format!("{}.to_string()", term.code),
            (Kind::Text, _) => format!("{}.to_string()", term.code),
            _ => format!("{}.to_text()", self.reference(term)?),
        })
    }

    pub fn name_text(&mut self, term: &Term) -> Result<String> {
        match term.kind == Kind::Text && (term.is_place || self.copies.contains(&term.code)) {
            true => self.by_reference(term),
            false => {
                let text = self.text(term)?;
                let own = text.strip_prefix('(');
                Ok(
                    match own.and_then(|own| own.strip_suffix(").to_string()")) {
                        Some(own) if own.ends_with("\" }") => own.into(),
                        _ => format!("&{text}"),
                    },
                )
            }
        }
    }

    pub fn reference(&self, term: &Term) -> Result<String> {
        let code = self.plain_reference(term)?;
        Ok(match (term.is_count, code.starts_with(['*', '&'])) {
            (true, true) => format!("({code}).kept_number()"),
            (true, false) => format!("{code}.kept_number()"),
            (false, _) => code,
        })
    }

    fn plain_reference(&self, term: &Term) -> Result<String> {
        if is_field_data(term) && !self.filled.is_empty() {
            return stop(format!("reads `{}` after it changed", term.code));
        }
        match term.kind {
            Kind::Constant => Ok(match &term.constant {
                Value::String(text) => quote(text),
                value => format!("json!({})", json_code(value)),
            }),
            Kind::Undefined => Ok(NOTHING.into()),
            Kind::Unknown(name) => stop(format!("reads `{name}`")),
            Kind::Choice => stop("uses a function or an object chosen by a name"),
            Kind::Data => stop(format!("uses `{}`", term.code)),
            Kind::Date | Kind::MaybeDate(_) => self.reference(&texts::date_value(term)),
            Kind::Answer if term.constant.is_null() => Ok(format!("{}.value", term.code)),
            Kind::Answer | Kind::MaybeResponse | Kind::Response => {
                stop("uses a response as a value")
            }
            Kind::Bool if term.code.starts_with('!') => Ok(format!("({})", term.code)),
            Kind::Link => Ok(format!("{}.href()", term.code)),
            Kind::MaybeLink => stop("uses an address that can be missing as a value"),
            Kind::LinkParams | Kind::Params => stop("uses the parameters of an address as a value"),
            Kind::Pattern => stop("uses a pattern as a value"),
            Kind::Promise => stop("uses a promise as a value"),
            Kind::Function(_) => stop("uses a function as a value"),
            Kind::Collator => stop("uses an order as a value"),
            Kind::Environment => stop("uses `process.env` as a value"),
            Kind::DateFormat | Kind::NumberFormat | Kind::Set => {
                Ok(format!("{}.kept()", term.code))
            }
            Kind::Documents => Ok(match term.is_place {
                true => format!("{}.iter().cloned().collect::<Value>()", term.code),
                false => format!("{}.into_iter().collect::<Value>()", term.code),
            }),
            Kind::Collections => Ok(format!("collections_by_slug(&{})", term.code)),
            Kind::Fields(members) if is_answer(members) => Ok(format!("json!({})", term.code)),
            Kind::Address => {
                let link = self.request_url(term)?;
                self.reference(&link)
            }
            Kind::BigInt
            | Kind::Bytes
            | Kind::Class
            | Kind::Cms
            | Kind::Context
            | Kind::Cookies
            | Kind::Database
            | Kind::Drizzle
            | Kind::Fetched
            | Kind::Fields(_)
            | Kind::Flag
            | Kind::Upload
            | Kind::Form
            | Kind::Hash
            | Kind::Headers
            | Kind::I18n
            | Kind::InlineTask
            | Kind::Jobs
            | Kind::KeyValues
            | Kind::Logger
            | Kind::Map
            | Kind::Marks
            | Kind::MaybeDrizzle
            | Kind::MaybeMap
            | Kind::MaybeSet
            | Kind::MaybeSql
            | Kind::MaybeTransaction
            | Kind::McpItems
            | Kind::Method
            | Kind::Parts
            | Kind::Query
            | Kind::Raw
            | Kind::Refinement
            | Kind::Request
            | Kind::ResponseHeaders
            | Kind::Scheduler
            | Kind::Schema
            | Kind::Sessions
            | Kind::Several
            | Kind::Sql
            | Kind::SqlParts
            | Kind::Stripe
            | Kind::Table
            | Kind::Tables
            | Kind::Tasks
            | Kind::Transaction
            | Kind::Translate => stop(format!("uses `{}` as a value", term.code)),
            Kind::Access => Ok(format!("access_value(&{})", term.code)),
            Kind::Error | Kind::Failure | Kind::SchemaError => self.error_part(term),
            _ => Ok(term.code.clone()),
        }
    }

    pub fn by_reference(&mut self, term: &Term) -> Result<String> {
        match term.kind {
            _ if term.is_count => self.reference(term),
            Kind::Collections => self.reference(term),
            Kind::Date | Kind::MaybeDate(_) => self.by_reference(&texts::date_value(term)),
            Kind::Dated if term.code.ends_with(')') || self.is_checked(term) => {
                self.reference(term)
            }
            Kind::Error | Kind::Failure | Kind::SchemaError => self.error_part(term),
            Kind::Constant => Ok(match &term.constant {
                Value::Null => "Value::Null".into(),
                value => constant_code(value),
            }),
            Kind::Bool | Kind::Integer | Kind::Number => Ok(bare(&term.code).into()),
            Kind::Documents => self.reference(term),
            Kind::Fields(_) => Ok(format!("&{}", self.reference(term)?)),
            Kind::Enumeration(..) | Kind::Header | Kind::Json | Kind::Undefined => {
                self.reference(term)
            }
            _ if self.copies.contains(&term.code) || matches!(term.code.as_str(), DATA | DOC) => {
                self.reference(term)
            }
            _ if term.is_place => Ok(format!("&{}", self.reference(term)?)),
            _ => Ok(bare(&self.reference(term)?).into()),
        }
    }

    pub fn json(&mut self, term: &Term, can_move: bool) -> Result<String> {
        let code = match term.kind {
            Kind::Date | Kind::MaybeDate(_) => self.reference(&texts::date_value(term))?,
            Kind::Error | Kind::Failure | Kind::SchemaError => self.error_part(term)?,
            Kind::Constant => constant_json(&term.constant),
            Kind::Bool | Kind::Integer | Kind::Number | Kind::Text => term.code.clone(),
            Kind::DateFormat
            | Kind::Documents
            | Kind::Fields(_)
            | Kind::NumberFormat
            | Kind::Set => self.reference(term)?,
            Kind::Item if !term.is_place => term.code.clone(),
            _ => self.json_option(term, can_move)?,
        };
        let is_block = code
            .strip_prefix("{\n")
            .is_some_and(|code| !code.trim_start().starts_with(['"', '(']));
        Ok(match is_block && !can_move {
            true => format!("({code})"),
            false => code,
        })
    }

    pub fn is_lent(&self, code: &str) -> bool {
        let root = code.split('.').next().unwrap_or_default();
        self.lent.contains(code) || root != self.root && self.lent.contains(root)
    }

    pub fn json_option(&mut self, term: &Term, can_move: bool) -> Result<String> {
        let is_lent = self.is_lent(&term.code) || is_state(&term.code);
        let is_kept = term.is_place && (is_lent || self.mode.copied.contains(&term.code));
        let can_move = can_move && !is_kept;
        let is_copy = self.copies.contains(&term.code) || self.given.contains_key(&term.code);
        Ok(match term.kind {
            Kind::Collections => format!("{}.cloned()", self.reference(term)?),
            Kind::Date | Kind::MaybeDate(_) => {
                self.json_option(&texts::date_value(term), can_move)?
            }
            Kind::Error | Kind::Failure | Kind::SchemaError if self.sink == Some(Sink::Log) => {
                format!("Some(Value::from({}))", self.error_part(term)?)
            }
            Kind::Error | Kind::Failure | Kind::SchemaError => self.error_part(term)?,
            Kind::Link => return stop("keeps an address as a value"),
            Kind::Constant => format!("Some({})", constant_value(&term.constant)),
            Kind::Undefined if !term.is_nothing() => {
                format!("{{\n{};\nNone\n}}", term.code)
            }
            Kind::Undefined => "None".into(),
            Kind::Owned if can_move || !term.is_place => term.code.clone(),
            Kind::Owned => format!("{}.clone()", term.code),
            Kind::Json => format!("{}.cloned()", term.code),
            Kind::Document if can_move || !term.is_place => {
                format!("Some(Value::from({}))", bare(&term.code))
            }
            Kind::Text
                if term.is_place && term.code.ends_with(".message")
                    || is_kept && !is_copy
                    || term.is_place
                        && [".cms.", ".collection.", ".global."]
                            .iter()
                            .any(|part| term.code.contains(part)) =>
            {
                format!("Some(Value::from({}.clone()))", term.code)
            }
            Kind::Bool | Kind::Integer | Kind::Text => {
                format!("Some(Value::from({}))", bare(&term.code))
            }
            Kind::DateFormat
            | Kind::Documents
            | Kind::Fields(_)
            | Kind::NumberFormat
            | Kind::Set => format!("Some({})", self.reference(term)?),
            Kind::Item if !term.is_place => format!("Some({})", term.code),
            _ => format!("{}.to_json()", self.reference(term)?),
        })
    }
}

fn is_owned_text(code: &str) -> bool {
    code.starts_with("format!")
        || code.starts_with(HELPER)
        || code.ends_with(".to_text()")
        || code.ends_with(".to_string()")
        || code.contains(".format(") && code.ends_with(')')
}

pub fn boolean(code: String) -> Term {
    match code.as_str() {
        "true" => Term::constant(true.into()),
        "false" => Term::constant(false.into()),
        _ => {
            let is_single = !code.contains(' ') || code.starts_with('(') && code.ends_with(')');
            Term::new(
                match is_single {
                    true => code,
                    false => format!("({code})"),
                },
                Kind::Bool,
            )
        }
    }
}

fn formatted(code: &str) -> Option<(&str, &str)> {
    let code = code.strip_prefix("format!(\"")?.strip_suffix(')')?;
    let (format, arguments) = code.split_once("\", ")?;
    (!format.contains('\\') && is_whole(arguments)).then_some((format, arguments))
}

pub fn bare(code: &str) -> &str {
    let is_balanced = |code: &str| {
        let mut depth = 0i32;
        code.chars().all(|letter| {
            match letter {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            depth >= 0
        })
    };
    match code
        .strip_prefix('(')
        .and_then(|code| code.strip_suffix(')'))
    {
        Some(inner) if !inner.is_empty() && is_balanced(inner) => inner,
        _ => code,
    }
}

pub fn constant_text(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                item => constant_text(item),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
        value => value.to_string(),
    }
}

fn constant_json(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        value => json_code(value),
    }
}

pub fn constant_code(value: &Value) -> String {
    match value {
        Value::String(text) => quote(text),
        Value::Bool(_) => value.to_string(),
        Value::Number(_) => integer(value),
        Value::Null => "Value::Null".into(),
        value => format!("json!({})", json_code(value)),
    }
}

pub fn constant_value(value: &Value) -> String {
    match value {
        Value::Null => "Value::Null".into(),
        Value::String(_) | Value::Bool(_) => format!("Value::from({})", constant_code(value)),
        value => format!("json!({})", json_code(value)),
    }
}
