use oxc::ast::ast::{BinaryExpression, BinaryOperator, Expression, LogicalOperator, UnaryOperator};
use serde_json::Value;

use super::{
    COLLECTION_CONFIG, COLLECTION_IN, Kind, Nothing, Part, Result, Term, Translator,
    calls::is_optional,
    dates::{is_date, is_kept},
    members::{OPERATION_ARGS, OPERATION_RESULT, OWN_JOB, VARIANTS},
    operations::DATA,
    part,
    responses::answered_value,
    stop,
    transactions::{is_transaction, lent},
    values::{bare, constant_code},
};
use crate::rust::quote;

const BROWSER: &[&str] = &["document", "localStorage", "navigator", "window"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Or,
    And,
    Compare,
    Unary,
}

#[derive(Clone, Debug)]
pub struct Condition {
    code: String,
    opposite: Option<String>,
    level: Level,
}

fn method_of(operator: BinaryOperator, is_swapped: bool) -> &'static str {
    match (operator, is_swapped) {
        (BinaryOperator::LessThan, false) | (BinaryOperator::GreaterThan, true) => "is_below",
        (BinaryOperator::GreaterThan, _) | (BinaryOperator::LessThan, _) => "is_above",
        (BinaryOperator::LessEqualThan, false) | (BinaryOperator::GreaterEqualThan, true) => {
            "is_at_most"
        }
        _ => "is_at_least",
    }
}

fn comparison(code: &str) -> Option<Condition> {
    let inner = bare(code);
    let is_plain = [" && ", " || ", "if ", "{"]
        .iter()
        .all(|part| !inner.contains(part));
    let (left, operator, right) = match (inner.split_once(" == "), inner.split_once(" != ")) {
        (Some((left, right)), None) => (left, "!=", right),
        (None, Some((left, right))) => (left, "==", right),
        _ => return None,
    };
    let is_one = !right.contains(" == ") && !right.contains(" != ");
    (inner.len() < code.len() && is_plain && is_one).then(|| {
        Condition::pair(
            inner.into(),
            format!("{left} {operator} {right}"),
            Level::Compare,
        )
    })
}

fn opposite(left: &str, operator: BinaryOperator, right: &str) -> String {
    let is_literal = left.starts_with(|letter: char| letter.is_ascii_digit() || letter == '-');
    match is_literal {
        true => format!("!({right}).{}({left})", method_of(operator, true)),
        false => format!("!{left}.{}({right})", method_of(operator, false)),
    }
}

impl Condition {
    pub fn constant(value: bool) -> Self {
        Self {
            code: value.to_string(),
            opposite: Some((!value).to_string()),
            level: Level::Unary,
        }
    }

    pub fn new(code: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            opposite: None,
            level: Level::Unary,
        }
    }

    pub fn ordered(left: &str, operator: BinaryOperator, right: &str) -> Self {
        Self::pair(
            format!("{left} {} {right}", operator.as_str()),
            opposite(left, operator, right),
            Level::Compare,
        )
    }

    fn pair(code: String, opposite: String, level: Level) -> Self {
        Self {
            code,
            opposite: Some(opposite),
            level,
        }
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn into_code(self) -> String {
        self.code
    }

    pub fn into_test(self) -> String {
        bare(&self.code).into()
    }

    pub fn as_constant(&self) -> Option<bool> {
        self.code.parse().ok()
    }

    fn at(&self, level: Level) -> String {
        match self.level < level {
            true => format!("({})", self.code),
            false => self.code.clone(),
        }
    }

    pub fn negate(self) -> Self {
        match self.opposite {
            Some(opposite) => Self {
                code: opposite,
                opposite: Some(self.code),
                level: self.level,
            },
            None => {
                let code = format!("!{}", self.at(Level::Unary));
                Self {
                    code,
                    opposite: Some(self.at(Level::Unary)),
                    level: Level::Unary,
                }
            }
        }
    }

    pub fn and(self, other: Self) -> Self {
        match (self.as_constant(), other.as_constant()) {
            (Some(true), _) => other,
            (Some(false), _) | (_, Some(true)) => self,
            _ => Self {
                code: format!("{} && {}", self.at(Level::And), other.at(Level::And)),
                opposite: None,
                level: Level::And,
            },
        }
    }

    pub fn or(self, other: Self) -> Self {
        match (self.as_constant(), other.as_constant()) {
            (Some(false), _) => other,
            (Some(true), _) | (_, Some(false)) => self,
            _ if self.code == other.code && self.code.ends_with(".is_none()") => self,
            _ => Self {
                code: format!("{} || {}", self.at(Level::Or), other.at(Level::And)),
                opposite: None,
                level: Level::Or,
            },
        }
    }

    pub fn choose(self, yes: Self, no: Self) -> Self {
        match (yes.as_constant(), no.as_constant()) {
            (Some(true), Some(false)) => self,
            (Some(false), Some(true)) => self.negate(),
            (Some(true), _) => self.or(no),
            (_, Some(false)) => self.and(yes),
            (Some(false), _) => self.negate().and(no),
            (_, Some(true)) => self.negate().or(yes),
            _ => Self {
                code: format!("if {} {{ {} }} else {{ {} }}", self.code, yes.code, no.code),
                opposite: None,
                level: Level::Or,
            },
        }
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn condition(&mut self, expression: &Expression<'a>) -> Result<Condition> {
        if self.is_gap(expression) {
            return Ok(Condition::new("unknown"));
        }
        let condition = self.condition_of(expression);
        condition.map_err(|stop| self.placed(stop, expression))
    }

    fn condition_of(&mut self, expression: &Expression<'a>) -> Result<Condition> {
        match expression.get_inner_expression() {
            Expression::UnaryExpression(unary) if unary.operator == UnaryOperator::LogicalNot => {
                Ok(self.condition(&unary.argument)?.negate())
            }
            Expression::LogicalExpression(logical)
                if logical.operator != LogicalOperator::Coalesce =>
            {
                let left = self.condition(&logical.left)?;
                let right = self.condition(&logical.right)?;
                Ok(match logical.operator {
                    LogicalOperator::And => left.and(right),
                    _ => left.or(right),
                })
            }
            Expression::ConditionalExpression(conditional) => {
                let test = self.condition(&conditional.test)?;
                let yes = self.condition(&conditional.consequent)?;
                let no = self.condition(&conditional.alternate)?;
                Ok(test.choose(yes, no))
            }
            Expression::BinaryExpression(binary) => match self.comparison(binary)? {
                Some(condition) => Ok(condition),
                None => {
                    let term = self.value(expression)?;
                    self.truthy(&term)
                }
            },
            inner => {
                if let Some(condition) = self.known_condition(inner, true)? {
                    return Ok(condition);
                }
                if let Some(Part::Call(call)) = part(inner)
                    && let Some(Part::Static(callee)) = part(&call.callee)
                    && callee.property.name == "add"
                    && let Some(code) = self.collection_change(call)?
                {
                    return Ok(Condition::new(format!("{{\n{code}\ntrue\n}}")));
                }
                if let Some(test) = self.headers_method_test(expression) {
                    return Ok(test);
                }
                let term = self.value(expression)?;
                self.truthy(&term)
            }
        }
    }

    fn known_condition(
        &mut self,
        expression: &Expression<'a>,
        is_test: bool,
    ) -> Result<Option<Condition>> {
        match part(expression) {
            Some(Part::Call(call)) if !is_test && is_optional(&call.callee) => Ok(None),
            Some(Part::Call(call)) => self.call_condition(call, is_test),
            _ => Ok(None),
        }
    }

    pub fn is_boolean(&mut self, expression: &Expression<'a>) -> bool {
        self.gives_boolean(expression, false)
    }

    pub fn gives_boolean(&mut self, expression: &Expression<'a>, is_test: bool) -> bool {
        match expression.get_inner_expression() {
            Expression::UnaryExpression(unary) => unary.operator == UnaryOperator::LogicalNot,
            Expression::BooleanLiteral(_) => true,
            Expression::LogicalExpression(logical) => {
                let is_or = logical.operator == LogicalOperator::Or;
                self.gives_boolean(&logical.left, is_test || is_or)
                    && self.gives_boolean(&logical.right, is_test)
            }
            Expression::ConditionalExpression(conditional) => {
                self.gives_boolean(&conditional.consequent, is_test)
                    && self.gives_boolean(&conditional.alternate, is_test)
            }
            Expression::BinaryExpression(binary) => {
                binary.operator.is_equality()
                    || binary.operator.is_compare()
                    || matches!(
                        binary.operator,
                        BinaryOperator::In | BinaryOperator::Instanceof
                    )
            }
            inner => self.try_out(|own| match own.known_condition(inner, is_test) {
                Ok(Some(_)) => true,
                _ => matches!(
                    own.value(expression),
                    Ok(Term {
                        kind: Kind::Bool,
                        ..
                    }) | Ok(Term {
                        kind: Kind::Constant,
                        constant: Value::Bool(_),
                        ..
                    })
                ),
            }),
        }
    }

    pub fn truthy(&mut self, term: &Term) -> Result<Condition> {
        let code = &term.code;
        Ok(match term.kind {
            Kind::Bool => comparison(code).unwrap_or_else(|| Condition::new(code)),
            Kind::Constant => Condition::constant(match &term.constant {
                Value::Null => false,
                Value::Bool(value) => *value,
                Value::Number(number) => number.as_f64() != Some(0.0),
                Value::String(text) => !text.is_empty(),
                Value::Array(_) | Value::Object(_) => true,
            }),
            Kind::BigInt => Condition::pair(
                format!("{code} != 0"),
                format!("{code} == 0"),
                Level::Compare,
            ),
            Kind::Undefined => Condition::constant(false),
            Kind::Answer => {
                let value = Condition::new(format!("{code}.value.is_truthy()"));
                match term.constant.is_null() {
                    true => existence(&format!("{code}.response"), true).or(value),
                    false => value,
                }
            }
            Kind::Optional
            | Kind::Failure
            | Kind::Flag
            | Kind::MaybeDate(_)
            | Kind::MaybeDrizzle
            | Kind::MaybeLink
            | Kind::MaybeResponse
            | Kind::MaybeMap
            | Kind::MaybeSet
            | Kind::MaybeSql
            | Kind::MaybeTransaction
            | Kind::SchemaError
            | Kind::Upload
            | Kind::Enumeration(_, true)
            | Kind::Fields(COLLECTION_CONFIG | COLLECTION_IN | OWN_JOB) => existence(code, true),
            Kind::Choice => self.is_known(term),
            Kind::Table => Condition::new(self.wait(code, Kind::Bool)?.code),
            Kind::Headers if let Some(test) = self.headers_test(term) => test,
            Kind::Address
            | Kind::Bytes
            | Kind::Cms
            | Kind::Context
            | Kind::Cookies
            | Kind::Data
            | Kind::Database
            | Kind::Date
            | Kind::DateFormat
            | Kind::Document
            | Kind::Documents
            | Kind::Drizzle
            | Kind::Enumeration(_, false)
            | Kind::Environment
            | Kind::Collator
            | Kind::Collections
            | Kind::Error
            | Kind::Fetched
            | Kind::Fields(_)
            | Kind::Form
            | Kind::Function(_)
            | Kind::Headers
            | Kind::Parts
            | Kind::Several
            | Kind::Class
            | Kind::Hash
            | Kind::I18n
            | Kind::InlineTask
            | Kind::NumberFormat
            | Kind::Jobs
            | Kind::KeyValues
            | Kind::Link
            | Kind::LinkParams
            | Kind::Logger
            | Kind::Map
            | Kind::Marks
            | Kind::McpItems
            | Kind::Method
            | Kind::Object
            | Kind::Params
            | Kind::Pattern
            | Kind::Promise
            | Kind::Query
            | Kind::Raw
            | Kind::Refinement
            | Kind::Request
            | Kind::Response
            | Kind::ResponseHeaders
            | Kind::Scheduler
            | Kind::Schema
            | Kind::Sessions
            | Kind::Set
            | Kind::Sql
            | Kind::SqlParts
            | Kind::Stripe
            | Kind::Tables
            | Kind::Tasks
            | Kind::Transaction
            | Kind::Translate => Condition::constant(true),
            Kind::Access => Condition::new(format!("{code}.is_denied()")).negate(),
            Kind::Integer if code.ends_with(".len()") => {
                compared(code, BinaryOperator::GreaterThan, 0)
            }
            Kind::Integer => compared(code, BinaryOperator::StrictEquality, 0).negate(),
            Kind::Dated
            | Kind::Entry
            | Kind::Found
            | Kind::Header
            | Kind::Item
            | Kind::Json
            | Kind::Number
            | Kind::Owned
            | Kind::Scalar
            | Kind::Text => Condition::new(format!("{code}.is_truthy()")),
            Kind::Unknown(name) => return stop(format!("reads `{name}`")),
        })
    }

    pub fn comparison(&mut self, binary: &BinaryExpression<'a>) -> Result<Option<Condition>> {
        use BinaryOperator::{
            Equality, GreaterEqualThan, GreaterThan, In, Inequality, LessEqualThan, LessThan,
            StrictEquality, StrictInequality,
        };
        let is_negated = matches!(binary.operator, Inequality | StrictInequality);
        let condition = match binary.operator {
            StrictEquality | StrictInequality | Equality | Inequality => {
                let is_loose = matches!(binary.operator, Equality | Inequality);
                if !is_loose {
                    self.check_gap(binary)?;
                }
                self.equality(&binary.left, &binary.right, is_loose)?
            }
            LessThan | LessEqualThan | GreaterThan | GreaterEqualThan => {
                let left = self.value(&binary.left)?;
                let right = self.value(&binary.right)?;
                if let Some(condition) = integers(&left, binary.operator, &right) {
                    return Ok(Some(condition));
                }
                if let Some((left, right)) = self.big_pair(&left, &right)? {
                    return Ok(Some(Condition::ordered(&left, binary.operator, &right)));
                }
                let is_number = |term: &Term| {
                    is_date(term)
                        || matches!(term.kind, Kind::Integer | Kind::Number)
                        || term.constant.is_number()
                };
                if is_date(&left) && is_kept(&right) || is_kept(&left) && is_date(&right) {
                    return stop("compares a date with a value");
                }
                if !is_number(&left) && !is_number(&right) {
                    let method = method_of(binary.operator, false);
                    let (left, right) = (self.reference(&left)?, self.by_reference(&right)?);
                    return Ok(Some(Condition::new(format!("{left}.{method}({right})"))));
                }
                let (left, right) = (self.number(&left)?, self.number(&right)?);
                Condition::ordered(&left, binary.operator, &right)
            }
            In => {
                let object = self.value(&binary.right)?;
                match object.kind {
                    Kind::Answer if !object.constant.is_null() => {
                        let key = self.key(&binary.left)?;
                        match key == constant_code(&object.constant) {
                            true => existence(&format!("{}.response", object.code), true),
                            false => Condition::new(format!("{}.value.has({key})", object.code)),
                        }
                    }
                    Kind::Error | Kind::Failure | Kind::SchemaError => {
                        let Expression::StringLiteral(key) = binary.left.get_inner_expression()
                        else {
                            return stop(format!("uses {}", self.snippet(binary)));
                        };
                        match key.value.as_str().unwrap_or_default() {
                            "message" | "stack" => self.truthy(&object)?,
                            key => {
                                let part = self.member(&object, key)?;
                                self.same(&part, &Term::undefined(), false)?.negate()
                            }
                        }
                    }
                    Kind::Fields(OPERATION_ARGS) => match self.key(&binary.left)?.as_str() {
                        "\"data\"" => existence(DATA, true),
                        "\"id\"" => existence(&format!("{}.id_ref()", object.code), true),
                        _ => return stop(format!("uses {}", self.snippet(binary))),
                    },
                    Kind::Collections => {
                        let key = self.value(&binary.left)?;
                        existence(&self.computed(&object, &key)?.code, true)
                    }
                    Kind::Fields(OPERATION_RESULT) if self.key(&binary.left)? == "\"docs\"" => {
                        Condition::new(format!("{}.has_docs()", object.code))
                    }
                    Kind::Json
                    | Kind::Owned
                    | Kind::Object
                    | Kind::Optional
                    | Kind::Document
                    | Kind::Item => {
                        let key = self.key(&binary.left)?;
                        Condition::new(format!("{}.has({key})", object.code))
                    }
                    _ => return stop(format!("uses {}", self.snippet(binary))),
                }
            }
            BinaryOperator::Instanceof => {
                let object = self.value(&binary.left)?;
                match (self.snippet(&binary.right).as_str(), object.kind) {
                    ("`Error`", Kind::Error)
                    | ("`Date`", Kind::Date)
                    | ("`NextResponse`" | "`Response`", Kind::Response) => {
                        Condition::constant(true)
                    }
                    ("`NextResponse`" | "`Response`", Kind::MaybeResponse) => {
                        existence(&object.code, true)
                    }
                    ("`NextResponse`" | "`Response`", Kind::Answer)
                        if object.constant.is_null() =>
                    {
                        existence(&format!("{}.response", object.code), true)
                    }
                    (
                        "`Date`",
                        Kind::Bool
                        | Kind::Constant
                        | Kind::Integer
                        | Kind::Item
                        | Kind::Json
                        | Kind::Number
                        | Kind::Owned
                        | Kind::Scalar
                        | Kind::Text
                        | Kind::Undefined,
                    ) => Condition::constant(false),
                    ("`Blob`" | "`File`", Kind::Entry) => {
                        Condition::new(format!("{}.is_file()", object.code))
                    }
                    ("`Array`", _) => {
                        Condition::new(format!("{}.is_array()", self.reference(&object)?))
                    }
                    (_, Kind::Error | Kind::SchemaError) => {
                        match self.is_error(&object, &binary.right)? {
                            Some(code) => Condition::new(code),
                            None => return stop(format!("uses {}", self.snippet(binary))),
                        }
                    }
                    _ => return stop(format!("uses {}", self.snippet(binary))),
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(match is_negated {
            true => condition.negate(),
            false => condition,
        }))
    }

    fn equality(
        &mut self,
        left: &Expression<'a>,
        right: &Expression<'a>,
        is_loose: bool,
    ) -> Result<Condition> {
        for (one, two) in [(left, right), (right, left)] {
            if let Expression::UnaryExpression(unary) = one.get_inner_expression()
                && unary.operator == UnaryOperator::Typeof
                && let Expression::StringLiteral(name) = two.get_inner_expression()
            {
                if self.is_global(&unary.argument)
                    && BROWSER.contains(&self.snippet(&unary.argument).trim_matches('`'))
                {
                    return Ok(Condition::constant(name.value == "undefined"));
                }
                if let Some(test) = self.headers_method_test(&unary.argument) {
                    return Ok(match name.value.as_str() {
                        Some("function") => test,
                        Some("undefined") => test.negate(),
                        _ => Condition::constant(false),
                    });
                }
                let term = self.value(&unary.argument)?;
                return self.type_check(&term, name.value.as_str().unwrap_or_default());
            }
        }
        if let Some(condition) = self.class_test(left, right)? {
            return Ok(condition);
        }
        self.check_identity(left, right)?;
        let left = self.value(left)?;
        let right = self.value(right)?;
        let is_empty = |term: &Term| {
            term.kind == Kind::Undefined || (term.kind == Kind::Constant && term.constant.is_null())
        };
        if is_loose && !is_empty(&left) && !is_empty(&right) {
            return stop("uses `==`");
        }
        let (left, right) = match left.kind {
            Kind::Constant | Kind::Undefined => (right, left),
            _ => (left, right),
        };
        self.same(&left, &right, is_loose)
    }

    pub fn type_check(&mut self, term: &Term, name: &str) -> Result<Condition> {
        let code = &term.code;
        if let Some(test) = self.headers_test(term) {
            return Ok(match name {
                "object" => test,
                "undefined" => test.negate(),
                _ => Condition::constant(false),
            });
        }
        Ok(match (term.kind, name) {
            (Kind::Bool, _) => Condition::constant(name == "boolean"),
            (Kind::Text, _) => Condition::constant(name == "string"),
            (Kind::Function(_), _) => Condition::constant(name == "function"),
            (Kind::Method | Kind::Scheduler, _) => Condition::constant(name == "function"),
            (Kind::BigInt, _) => Condition::constant(name == "bigint"),
            (Kind::Integer | Kind::Number, _) => Condition::constant(name == "number"),
            (Kind::Undefined, _) if term.is_nothing() => Condition::constant(name == "undefined"),
            (Kind::Constant, _) => Condition::constant(
                name == match term.constant {
                    Value::Bool(_) => "boolean",
                    Value::Number(_) => "number",
                    Value::String(_) => "string",
                    _ => "object",
                },
            ),
            (
                Kind::Address
                | Kind::Cms
                | Kind::Context
                | Kind::Database
                | Kind::Date
                | Kind::Document
                | Kind::Documents
                | Kind::Error
                | Kind::Fetched
                | Kind::Headers
                | Kind::I18n
                | Kind::Jobs
                | Kind::Link
                | Kind::Map
                | Kind::Marks
                | Kind::Object
                | Kind::Params
                | Kind::Raw
                | Kind::Request
                | Kind::Response
                | Kind::Set,
                _,
            ) => Condition::constant(name == "object"),
            (Kind::Access, "boolean" | "object") => {
                let test = format!("matches!({code}, Access::Where(_))");
                match name {
                    "object" => Condition::new(test),
                    _ => Condition::new(test).negate(),
                }
            }
            (Kind::Failure | Kind::Optional | Kind::SchemaError, "undefined") => {
                existence(code, false)
            }
            (Kind::Failure | Kind::Optional | Kind::SchemaError, "object") => existence(code, true),
            (Kind::Failure | Kind::SchemaError, _) => Condition::constant(false),
            (Kind::Json | Kind::Owned | Kind::Item | Kind::Scalar, "undefined") => {
                Condition::new(format!("{code}.is_undefined()"))
            }
            (
                Kind::Json | Kind::Owned | Kind::Item | Kind::Scalar | Kind::Entry | Kind::Header,
                _,
            ) => {
                let name = quote(name);
                Condition::pair(
                    format!("{code}.type_of() == {name}"),
                    format!("{code}.type_of() != {name}"),
                    Level::Compare,
                )
            }
            (Kind::Choice, "undefined") => self.is_known(term).negate(),
            (Kind::Choice, "function") if self.chooses_functions(term) => self.is_known(term),
            _ => return stop("uses `typeof`"),
        })
    }

    pub fn same(&mut self, left: &Term, right: &Term, is_loose: bool) -> Result<Condition> {
        if let Some(condition) = integers(left, BinaryOperator::StrictEquality, right) {
            return Ok(condition);
        }
        if !is_loose && (left.kind == Kind::BigInt) != (right.kind == Kind::BigInt) {
            return Ok(Condition::constant(false));
        }
        if let Some((left, right)) = self.big_pair(left, right)? {
            return Ok(Condition::pair(
                format!("{left} == {right}"),
                format!("{left} != {right}"),
                Level::Compare,
            ));
        }
        if is_transaction(left) && is_transaction(right) {
            let (left, right) = (lent(left), lent(right));
            return Ok(Condition::pair(
                format!("{left} == {right}"),
                format!("{left} != {right}"),
                Level::Compare,
            ));
        }
        let code = &left.code;
        let missing = || existence(code, false);
        let is_null = right.kind == Kind::Constant && right.constant.is_null();
        let is_undefined = right.kind == Kind::Undefined;
        if (is_null || is_undefined) && left.kind == Kind::Answer {
            let is_missing = self.same(&answered_value(left), right, is_loose)?;
            return Ok(match left.constant.is_null() {
                true => existence(&format!("{code}.response"), false).and(is_missing),
                false => is_missing,
            });
        }
        if is_null || is_undefined {
            if let Some(test) = self.headers_test(left) {
                return Ok(match is_undefined || is_loose {
                    true => test.negate(),
                    false => Condition::constant(false),
                });
            }
            return Ok(match left.kind {
                Kind::MaybeDate(Nothing::Either) if !is_loose => {
                    return stop("tells `null` from `undefined` in place of a date");
                }
                Kind::MaybeDate(nothing) if !is_loose && is_null != (nothing == Nothing::Null) => {
                    Condition::constant(false)
                }
                Kind::Constant if left.constant.is_null() => {
                    Condition::constant(is_null || is_loose)
                }
                Kind::Undefined => Condition::constant(is_undefined || is_loose),
                Kind::Optional
                | Kind::Failure
                | Kind::Flag
                | Kind::MaybeDate(_)
                | Kind::MaybeDrizzle
                | Kind::MaybeLink
                | Kind::MaybeResponse
                | Kind::MaybeMap
                | Kind::MaybeSet
                | Kind::MaybeSql
                | Kind::MaybeTransaction
                | Kind::SchemaError
                | Kind::Upload
                | Kind::Enumeration(_, true) => missing(),
                Kind::Entry | Kind::Header => match is_null || is_loose {
                    true => missing(),
                    false => Condition::constant(false),
                },
                Kind::Dated
                | Kind::Found
                | Kind::Json
                | Kind::Owned
                | Kind::Scalar
                | Kind::Item => Condition::new(match (is_loose, is_null) {
                    (true, _) => format!("{code}.is_nullish()"),
                    (false, true) => format!("{code}.is_null()"),
                    (false, false) => format!("{code}.is_undefined()"),
                }),
                Kind::Choice if is_loose || is_undefined => self.is_known(left).negate(),
                Kind::Choice => return stop("compares a function or an object chosen by a name"),
                Kind::Unknown(name) => return stop(format!("reads `{name}`")),
                _ => Condition::constant(false),
            });
        }
        if let (Kind::Enumeration(name, is_optional), Kind::Constant) = (left.kind, right.kind) {
            let Some(variant) = variant(name, &right.constant) else {
                return stop(format!("compares with {}", right.constant));
            };
            let variant = match is_optional {
                true => format!("Some({name}::{variant})"),
                false => format!("{name}::{variant}"),
            };
            return Ok(Condition::pair(
                format!("{code} == {variant}"),
                format!("{code} != {variant}"),
                Level::Compare,
            ));
        }
        match (left.kind, right.kind, &right.constant) {
            (Kind::Constant, Kind::Constant, _) => {
                Ok(Condition::constant(left.constant == right.constant))
            }
            (Kind::Text, Kind::Constant, Value::String(text)) => {
                let code = match code.ends_with(".name.to_string()") {
                    true => code.trim_end_matches(".to_string()"),
                    false => code,
                };
                Ok(Condition::pair(
                    format!("{code} == {}", quote(text)),
                    format!("{code} != {}", quote(text)),
                    Level::Compare,
                ))
            }
            (Kind::Bool, Kind::Constant, Value::Bool(value)) => Ok(match value {
                true => Condition::new(code),
                false => Condition::new(code).negate(),
            }),
            (Kind::Bool, Kind::Constant, _) => Ok(Condition::constant(false)),
            _ => {
                let right = self.by_reference(right)?;
                let left = self.reference(left)?;
                Ok(Condition::new(format!("{left}.is({right})")))
            }
        }
    }
}

fn integers(left: &Term, operator: BinaryOperator, right: &Term) -> Option<Condition> {
    if left.kind != Kind::Integer {
        return None;
    }
    match (right.kind, right.constant.as_i64()) {
        (Kind::Constant, Some(number)) => Some(compared(&left.code, operator, number)),
        (Kind::Integer, _) if left.code.ends_with(".len()") == right.code.ends_with(".len()") => {
            Some(relation(&left.code, operator, &right.code))
        }
        _ => None,
    }
}

pub fn relation(left: &str, operator: BinaryOperator, right: &str) -> Condition {
    let pair = |own: &str, opposite: &str| {
        Condition::pair(
            format!("{left} {own} {right}"),
            format!("{left} {opposite} {right}"),
            Level::Compare,
        )
    };
    match operator {
        BinaryOperator::StrictEquality => pair("==", "!="),
        BinaryOperator::LessThan => pair("<", ">="),
        BinaryOperator::LessEqualThan => pair("<=", ">"),
        BinaryOperator::GreaterThan => pair(">", "<="),
        _ => pair(">=", "<"),
    }
}

fn compared(code: &str, operator: BinaryOperator, number: i64) -> Condition {
    let Some(list) = code.strip_suffix(".len()") else {
        return relation(code, operator, &number.to_string());
    };
    let is_empty = Condition::new(format!("{list}.is_empty()"));
    match (operator, number) {
        (BinaryOperator::StrictEquality | BinaryOperator::LessEqualThan, 0)
        | (BinaryOperator::LessThan, 1) => is_empty,
        (BinaryOperator::GreaterThan, 0) | (BinaryOperator::GreaterEqualThan, 1) => {
            is_empty.negate()
        }
        _ => relation(code, operator, &number.to_string()),
    }
}

pub fn existence(code: &str, is_there: bool) -> Condition {
    let (yes, no) = match code.strip_suffix(".first()") {
        Some(list) => (format!("!{list}.is_empty()"), format!("{list}.is_empty()")),
        None => (format!("{code}.is_some()"), format!("{code}.is_none()")),
    };
    match is_there {
        true => Condition::pair(yes, no, Level::Unary),
        false => Condition::pair(no, yes, Level::Unary),
    }
}

pub fn variant(name: &str, value: &Value) -> Option<&'static str> {
    let text = value.as_str()?;
    let (_, variants) = VARIANTS.iter().find(|(own, _)| *own == name)?;
    variants
        .iter()
        .find(|(own, _)| *own == text)
        .map(|(_, variant)| *variant)
}
