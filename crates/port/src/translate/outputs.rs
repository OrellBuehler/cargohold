use oxc::ast::ast::{Expression, LogicalOperator, ObjectExpression, UnaryOperator};
use serde_json::Value;

use super::{
    Kind, Nothing, Part, Result, Stop, TOOL_RESPONSE, Term, Translator, is_whole, maybe,
    members::DECISION,
    operations::{ARGS, RESULT},
    part, stop,
    values::{Property, bare, constant_code, constant_value},
};
use crate::{emit::filter, rust::quote, shapes::Signature};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Access,
    AccessCondition,
    AfterError,
    Answer,
    AuthorizedMcp,
    BigInt,
    Condition,
    Count,
    Date,
    Document,
    Documents,
    Drizzle,
    Fetched,
    Emails,
    Error,
    DefaultOperation,
    DefaultResult,
    FieldValue,
    Headers,
    Locales,
    Link,
    MaybeDrizzle,
    Map,
    MaybeDate(Nothing),
    MaybeLink,
    MaybeResponse,
    MaybeSql,
    Next,
    Number,
    Options,
    OptionalString,
    OptionalWhere,
    OwnDocument,
    Prompt,
    Raw,
    Resource,
    Response,
    Schedule,
    Set,
    Several,
    Slugs,
    Sql,
    Strategy,
    String,
    Task,
    Texts,
    Tool,
    Unit,
    User,
    Validity,
    Value,
}

impl Output {
    pub fn candidates(signature: &Signature) -> &'static [Self] {
        match signature.output {
            "Access" => &[Self::AccessCondition, Self::Access],
            "AuthStrategyResult" => &[Self::Strategy],
            "AuthorizedMcp" => &[Self::AuthorizedMcp],
            "bool" | "TransformPlan" => &[Self::Condition],
            "Validity" => &[Self::Validity],
            "Document" => &[Self::OwnDocument],
            "FieldHookOutput" | "Option<Value>" => &[Self::FieldValue],
            "HeaderMap" => &[Self::Headers],
            "Option<AfterErrorResult>" => &[Self::AfterError],
            "Option<Document>" => &[Self::Document],
            "Option<OperationArgs>" => &[Self::DefaultOperation],
            "Option<OperationResult>" => &[Self::DefaultResult],
            "Option<String>" => &[Self::OptionalString],
            "Option<User>" => &[Self::User],
            "Option<Vec<String>>" => &[Self::Slugs],
            "Option<Where>" => &[Self::OptionalWhere],
            "PromptResponse" => &[Self::Prompt],
            "ResourceResponse" => &[Self::Resource],
            "Response" => &[Self::Response],
            "ScheduleDecision" => &[Self::Schedule],
            "String" => &[Self::String],
            "TaskOutput" => &[Self::Task],
            "ToolResponse" => &[Self::Tool],
            "Value" => &[Self::Value],
            "Vec<Document>" => &[Self::Documents],
            "Vec<LocaleConfig>" => &[Self::Locales],
            "Vec<SelectOption>" => &[Self::Options],
            "Vec<String>" => &[Self::Texts],
            "Emails" => &[Self::Emails],
            "i64" => &[Self::Count],
            "()" => &[Self::Unit],
            _ => &[],
        }
    }

    pub fn is_plain(self) -> bool {
        matches!(
            self,
            Self::Answer
                | Self::Condition
                | Self::Date
                | Self::Document
                | Self::FieldValue
                | Self::MaybeDate(_)
                | Self::MaybeResponse
                | Self::OptionalString
                | Self::Response
                | Self::Value
        )
    }

    pub fn rust(self) -> &'static str {
        match self {
            Self::Access => "Access",
            Self::AfterError => "Option<AfterErrorResult>",
            Self::Answer => "Answer",
            Self::AccessCondition | Self::Condition => "bool",
            Self::Count => "i64",
            Self::BigInt => "i128",
            Self::Error => "Error",
            Self::Date => "f64",
            Self::Document => "Option<Document>",
            Self::Documents => "Vec<Document>",
            Self::Emails => "Vec<EmailMessage>",
            Self::DefaultOperation => "Option<OperationArgs>",
            Self::Drizzle => "Drizzle",
            Self::Fetched => "Fetched",
            Self::Link => "Url",
            Self::MaybeDrizzle => "Option<Drizzle>",
            Self::Map => "Map",
            Self::MaybeDate(_) => "Option<f64>",
            Self::Raw => "Bytes",
            Self::Set => "Set",
            Self::Several => "()",
            Self::MaybeLink => "Option<Url>",
            Self::MaybeSql => "Option<Sql>",
            Self::Sql => "Sql",
            Self::DefaultResult => "Option<OperationResult>",
            Self::FieldValue => "Option<Value>",
            Self::Headers => "HeaderMap",
            Self::Locales => "Vec<LocaleConfig>",
            Self::MaybeResponse => "Option<Response>",
            Self::Next => "()",
            Self::Number => "f64",
            Self::Options => "Vec<SelectOption>",
            Self::OptionalString => "Option<String>",
            Self::OptionalWhere => "Option<Where>",
            Self::OwnDocument => "Document",
            Self::Prompt => "PromptResponse",
            Self::Resource => "ResourceResponse",
            Self::Response => "Response",
            Self::Schedule => "ScheduleDecision",
            Self::AuthorizedMcp => "AuthorizedMcp",
            Self::Slugs => "Option<Vec<String>>",
            Self::Strategy => "AuthStrategyResult",
            Self::String => "String",
            Self::Task => "TaskOutput",
            Self::Texts => "Vec<String>",
            Self::Tool => "ToolResponse",
            Self::Unit => "()",
            Self::User => "Option<User>",
            Self::Validity => "Validity",
            Self::Value => "Value",
        }
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn leaf(&self, code: impl Into<String>) -> String {
        let code = code.into();
        let code = match bare(&code) {
            own if own.starts_with("if ") || own.starts_with("match ") => own,
            _ => &code,
        };
        match self.mode.throws {
            true => as_result(code),
            false => code.into(),
        }
    }

    fn field_value(&self, value: String) -> String {
        match self.mode.fills_output {
            true => format!("FieldHookOutput {{ value: {value}, ..output }}"),
            false => value,
        }
    }

    pub fn nothing(&self, output: Output) -> Result<String> {
        if output == Output::Next {
            return Ok(match &self.jumps.collects {
                Some(_) if self.jumps.drops_missing => String::new(),
                Some(list) => format!("{list}.push(Value::Null);"),
                None => "()".into(),
            });
        }
        if output == Output::FieldValue && self.mode.fills_output {
            return Ok(self.leaf("output"));
        }
        if let (Output::Document, Some(place)) = (output, &self.mode.kept) {
            return Ok(self.leaf(format!("Some({place})")));
        }
        if matches!(output, Output::DefaultOperation | Output::DefaultResult)
            && let Some(place) = &self.mode.kept
        {
            return Ok(self.leaf(format!("Some({place})")));
        }
        Ok(self.leaf(match output {
            Output::Access => "Access::Deny",
            Output::AccessCondition | Output::Condition => "false",
            Output::Answer => "Answer::default()",
            Output::Strategy => "AuthStrategyResult::default()",
            Output::AfterError
            | Output::Document
            | Output::DefaultOperation
            | Output::DefaultResult
            | Output::FieldValue
            | Output::MaybeDrizzle
            | Output::MaybeDate(Nothing::Undefined)
            | Output::MaybeLink
            | Output::MaybeResponse
            | Output::MaybeSql
            | Output::OptionalString
            | Output::OptionalWhere
            | Output::Slugs
            | Output::User => "None",
            Output::Headers => "headers",
            Output::Number => "f64::NAN",
            Output::Task => "Document::new()",
            Output::Next | Output::Unit => "()",
            Output::Validity => "Validity::Valid",
            Output::Value => "Value::Null",
            Output::Count
            | Output::BigInt
            | Output::Error
            | Output::Date
            | Output::Map
            | Output::MaybeDate(_)
            | Output::Raw
            | Output::Set
            | Output::Several
            | Output::Documents
            | Output::Drizzle
            | Output::Fetched
            | Output::Link
            | Output::Emails
            | Output::Locales
            | Output::Options
            | Output::OwnDocument
            | Output::Prompt
            | Output::Resource
            | Output::Response
            | Output::AuthorizedMcp
            | Output::Schedule
            | Output::Sql
            | Output::String
            | Output::Texts
            | Output::Tool => return stop("may return nothing"),
        }))
    }

    pub fn output(&mut self, expression: &Expression<'a>, output: Output) -> Result<String> {
        if self.is_gap(expression) {
            return Ok("unknown".into());
        }
        let code = self.output_of(expression, output);
        code.map_err(|stop| self.placed(stop, expression))
    }

    fn output_of(&mut self, expression: &Expression<'a>, output: Output) -> Result<String> {
        let expression = match expression.get_inner_expression() {
            Expression::AwaitExpression(awaited) => &awaited.argument,
            inner => inner,
        };
        if let Expression::NewExpression(new) = expression.get_inner_expression()
            && let Some(delay) = self.delayed(new)
        {
            let time = self.value(delay.time)?;
            let time = self.sleep_for(&time)?.code;
            let value = match delay.value {
                Some(value) => self.output(value, output)?,
                None => self.nothing(output)?,
            };
            return Ok(format!("{{\n{time};\n{value}\n}}"));
        }
        match part(expression) {
            Some(Part::Call(call)) if output != Output::Several && self.has_steps(call, output) => {
                self.delegated(call, output)
            }
            _ => self.direct(expression, output),
        }
    }

    pub fn direct(&mut self, expression: &Expression<'a>, output: Output) -> Result<String> {
        if output == Output::Condition {
            let condition = self.condition(expression)?.into_code();
            return Ok(self.leaf(condition));
        }
        if output == Output::AccessCondition && self.gives_boolean(expression, true) {
            let condition = self.condition(expression)?.into_code();
            return Ok(self.leaf(condition));
        }
        match expression.get_inner_expression() {
            Expression::ConditionalExpression(conditional) => {
                let test = self.condition(&conditional.test)?;
                if let Some(test) = test.as_constant() {
                    let branch = match test {
                        true => &conditional.consequent,
                        false => &conditional.alternate,
                    };
                    return self.output(branch, output);
                }
                let yes = self.output(&conditional.consequent, output)?;
                let no = self.output(&conditional.alternate, output)?;
                return Ok(format!(
                    "if {} {{ {yes} }} else {{ {no} }}",
                    test.into_test()
                ));
            }
            Expression::LogicalExpression(logical)
                if logical.operator == LogicalOperator::And
                    && matches!(output, Output::Access | Output::AccessCondition) =>
            {
                let test = self.condition(&logical.left)?;
                if output == Output::AccessCondition {
                    if !self.gives_boolean(&logical.right, true) {
                        return stop("returns a value that is not a boolean");
                    }
                    let right = self.condition(&logical.right)?;
                    return Ok(self.leaf(test.and(right).into_code()));
                }
                let yes = self.output(&logical.right, output)?;
                let no = self.nothing(output)?;
                return Ok(format!(
                    "if {} {{ {yes} }} else {{ {no} }}",
                    test.into_test()
                ));
            }
            Expression::LogicalExpression(logical)
                if logical.operator == LogicalOperator::Or
                    && matches!(output, Output::Access | Output::Validity)
                    && self.gives_boolean(&logical.left, true) =>
            {
                let test = self.condition(&logical.left)?;
                let yes = self.constant(output, &Value::Bool(true))?;
                let no = self.output(&logical.right, output)?;
                return Ok(match test.as_constant() {
                    Some(true) => yes,
                    Some(false) => no,
                    None => format!("if {} {{ {yes} }} else {{ {no} }}", test.into_test()),
                });
            }
            Expression::ObjectExpression(object)
                if matches!(output, Output::Access | Output::OptionalWhere) =>
            {
                let filter = match self.filter(object) {
                    Err(Stop::Reason(_)) => format!("Where::from({})", self.object(object)?.code),
                    filter => filter?,
                };
                return Ok(self.leaf(match output {
                    Output::Access => format!("Access::Where({filter})"),
                    _ => format!("Some({filter})"),
                }));
            }
            Expression::UnaryExpression(unary)
                if unary.operator == UnaryOperator::Void && output == Output::Unit =>
            {
                return stop("uses `void`");
            }
            _ if output == Output::Response => return self.response(expression),
            Expression::ObjectExpression(object) if output == Output::Answer => {
                let (value, response) = self.object_parts(object)?;
                return self.answer_of(&value, response);
            }
            Expression::ArrayExpression(list)
                if output == Output::Answer
                    && let Some(code) = self.answer_list(list)? =>
            {
                return Ok(code);
            }
            Expression::ObjectExpression(object)
                if matches!(output, Output::AfterError | Output::Strategy) =>
            {
                let code = self.parts(object, output)?;
                return Ok(self.leaf(code));
            }
            Expression::ObjectExpression(object)
                if matches!(output, Output::DefaultOperation | Output::DefaultResult) =>
            {
                return self.operation(object, output);
            }
            Expression::ObjectExpression(object)
                if matches!(output, Output::Prompt | Output::Resource | Output::Tool) =>
            {
                let code = self.answer(object, output)?;
                return Ok(self.leaf(code));
            }
            Expression::ObjectExpression(object) if output == Output::AuthorizedMcp => {
                let code = self.authorized_mcp(object)?;
                return Ok(self.leaf(code));
            }
            Expression::ObjectExpression(object) if output == Output::Several => {
                return self.several(object);
            }
            Expression::ObjectExpression(object) if output == Output::Schedule => {
                let code = self.decision(object)?;
                return Ok(self.leaf(code));
            }
            Expression::ObjectExpression(object) if output == Output::Task => {
                let mut code = String::from("Document::new()");
                for property in self.properties(object)? {
                    code = match property {
                        Property::Value(key, value) if key == "output" => {
                            let term = self.value(value)?;
                            match term.constant.is_null() && term.kind == Kind::Constant {
                                true => "Document::new()".into(),
                                false => self.document(&term)?,
                            }
                        }
                        _ => return stop("returns more than the output of a task"),
                    };
                }
                return Ok(self.leaf(code));
            }
            _ => {}
        }
        if output == Output::Error {
            let error = self.error(expression)?;
            return Ok(self.leaf(error));
        }
        let term = self.any_value(expression)?;
        if output == Output::BigInt {
            return match term.kind {
                Kind::BigInt => Ok(self.leaf(bare(&term.code))),
                _ => stop("does not return a `BigInt`"),
            };
        }
        if output == Output::Date {
            return match term.kind {
                Kind::Date => Ok(self.leaf(bare(&term.code))),
                _ => stop("does not return a date"),
            };
        }
        if let Output::MaybeDate(nothing) = output {
            return match term.kind {
                Kind::MaybeDate(own) if own != nothing => stop("does not return a date"),
                Kind::Date | Kind::MaybeDate(_) => {
                    Ok(self.leaf(maybe::optional(&term).unwrap_or_default()))
                }
                _ => stop("does not return a date"),
            };
        }
        if output == Output::Number {
            let number = self.number(&term)?;
            return Ok(self.leaf(bare(&number)));
        }
        if output == Output::Count && term.kind != Kind::Integer {
            if let Some(number) = term.constant.as_i64() {
                return Ok(self.leaf(number.to_string()));
            }
            let number = self.number(&term)?;
            return Ok(self.leaf(format!("{number} as i64")));
        }
        self.returned(&term, output)
    }

    fn constant(&mut self, output: Output, value: &Value) -> Result<String> {
        let code = match (output, value) {
            (Output::Access, Value::Bool(true)) => "Access::Allow".into(),
            (Output::Access | Output::AccessCondition, Value::Null) => {
                return self.nothing(output);
            }
            (Output::Access, Value::Bool(false)) => "Access::Deny".into(),
            (Output::Access, Value::Object(_)) => format!("Access::Where({})", filter(value)),
            (Output::AccessCondition, Value::Bool(value)) => value.to_string(),
            (Output::AfterError | Output::Slugs, Value::Null)
            | (Output::Slugs, Value::Bool(true)) => "None".into(),
            (Output::Options, Value::Array(_)) => format!("list_of({})", constant_json(value)),
            (Output::Slugs, Value::Array(_)) => {
                format!("Some(list_of({}))", constant_json(value))
            }
            (Output::Validity, Value::Bool(true)) => "Validity::Valid".into(),
            (Output::Validity, Value::String(text)) => format!("Validity::from({})", quote(text)),
            (Output::Documents, Value::Array(items)) if items.is_empty() => "Vec::new()".into(),
            (Output::Documents | Output::Texts, Value::Array(_)) => {
                format!("list_of({})", constant_json(value))
            }
            (Output::OwnDocument, Value::Object(object)) if object.is_empty() => {
                "Document::new()".into()
            }
            (Output::OwnDocument, Value::Object(_)) => {
                format!("document! {}", crate::rust::json(value))
            }
            (Output::User, Value::Null) => "None".into(),
            (Output::FieldValue, value) => {
                self.field_value(format!("Some({})", constant_value(value)))
            }
            (Output::Value, value) => constant_value(value),
            (
                Output::Document
                | Output::MaybeDrizzle
                | Output::MaybeDate(Nothing::Null)
                | Output::MaybeLink
                | Output::MaybeResponse
                | Output::MaybeSql
                | Output::OptionalString
                | Output::OptionalWhere,
                Value::Null,
            ) => "None".into(),
            (Output::Document, Value::Object(object)) if object.is_empty() => {
                "Some(Document::new())".into()
            }
            (Output::Document, Value::Object(_)) => {
                format!("Some(document! {})", crate::rust::json(value))
            }
            (Output::OptionalString, Value::String(text)) => {
                format!("Some({}.into())", quote(text))
            }
            (Output::OptionalWhere, Value::Object(_)) => format!("Some({})", filter(value)),
            (Output::String, Value::String(text)) => format!("{}.into()", quote(text)),
            (Output::Unit, _) => "()".into(),
            (Output::Task, Value::Object(result)) if result.is_empty() => "Document::new()".into(),
            _ => return stop(format!("returns `{}`", constant_code(value))),
        };
        Ok(self.leaf(code))
    }

    fn moved(&self, term: &Term) -> String {
        match self.keeps_values || self.given.contains_key(&term.code) {
            true => maybe::owned(term),
            false => bare(&term.code).into(),
        }
    }

    pub fn user_of(&mut self, term: &Term) -> Result<String> {
        let code = &term.code;
        if term.is_nothing() || term.constant.is_null() && term.kind == Kind::Constant {
            return Ok("None".into());
        }
        if term.kind == Kind::Optional && code.ends_with("req.user") {
            return Ok(format!("{code}.clone()"));
        }
        let user = self.json_option(term, true)?;
        Ok(format!("{user}.object().map(User::from)"))
    }

    fn returned(&mut self, term: &Term, output: Output) -> Result<String> {
        let is_effect = output == Output::Unit && self.acts(term);
        if is_effect || term.kind == Kind::Undefined && !term.is_nothing() {
            let nothing = self.nothing(output)?;
            return Ok(format!("{{\n{};\n{nothing}\n}}", term.code));
        }
        if output == Output::Answer {
            return self.returned_answer(term);
        }
        if output == Output::Several {
            return self.returned_several(term);
        }
        match term.kind {
            Kind::Constant => {
                let constant = term.constant.clone();
                return self.constant(output, &constant);
            }
            Kind::Undefined => return self.nothing(output),
            _ => {}
        }
        let is_default = matches!(output, Output::DefaultOperation | Output::DefaultResult);
        if is_default && matches!(term.code.as_str(), ARGS | RESULT) {
            return self.nothing(output);
        }
        if self.keeps_values
            && !is_default
            && term.is_place
            && matches!(term.kind, Kind::Document | Kind::Owned)
        {
            let copy = Term::new(format!("{}.clone()", term.code), term.kind);
            return self.returned(&copy, output);
        }
        let code = &term.code;
        let code = match (output, term.kind) {
            (Output::Drizzle, Kind::Drizzle)
            | (Output::Fetched, Kind::Fetched)
            | (Output::Link, Kind::Link)
            | (Output::Map, Kind::Map)
            | (Output::Raw, Kind::Raw)
            | (Output::Set, Kind::Set)
            | (Output::Sql, Kind::Sql) => self.moved(term),
            (Output::Drizzle, Kind::MaybeDrizzle) => {
                self.must_throw()?;
                format!("{}.connected()?", maybe::owned(term))
            }
            (Output::MaybeDrizzle, Kind::Drizzle | Kind::MaybeDrizzle)
            | (Output::MaybeLink, Kind::Link | Kind::MaybeLink)
            | (Output::MaybeSql, Kind::MaybeSql | Kind::Sql) => {
                maybe::optional(term).unwrap_or_default()
            }
            (Output::MaybeResponse, Kind::Response) => format!("Some({code})"),
            (Output::MaybeResponse, Kind::MaybeResponse) => code.clone(),
            (Output::MaybeResponse, Kind::Answer) if term.constant.is_null() => {
                format!("{code}.response")
            }
            (Output::Access, Kind::Access)
            | (Output::Count, Kind::Integer)
            | (Output::OwnDocument, Kind::Document)
            | (Output::Schedule, Kind::Fields(DECISION))
            | (Output::Tool, Kind::Fields(TOOL_RESPONSE)) => code.clone(),
            (Output::Documents, Kind::Documents) if code == "args.data" => code.clone(),
            (Output::Documents | Output::Texts, _) => {
                format!("list_of({})", self.by_reference(term)?)
            }
            (Output::Locales, _) if code == "args.locales.listed()" => "args.locales".into(),
            (Output::Locales, _) => {
                format!("locales_of(&args.locales, {})", self.by_reference(term)?)
            }
            (Output::User, _) => self.user_of(term)?,
            (Output::Access, Kind::Bool) if code.starts_with('!') => format!("({code}).into()"),
            (Output::Access, Kind::Bool) => format!("{code}.into()"),
            (Output::Access, Kind::Document) => format!("Access::Where({code}.into())"),
            (Output::OptionalWhere, Kind::Document) => format!("Some({code}.into())"),
            (Output::Validity, Kind::Text) => format!("Validity::from({code})"),
            (
                Output::Validity,
                Kind::Entry | Kind::Item | Kind::Json | Kind::Optional | Kind::Owned | Kind::Scalar,
            ) => format!("validity({})", self.by_reference(term)?),
            (Output::FieldValue, _) => {
                let value = self.json_option(term, true)?;
                self.field_value(value)
            }
            (Output::Value, Kind::Bool | Kind::Text | Kind::Document) => {
                format!("Value::from({})", bare(code))
            }
            (Output::Value, _) => {
                let value = self.json_option(term, true)?;
                let known = value
                    .strip_prefix("Some(")
                    .and_then(|own| own.strip_suffix(')'));
                match known.filter(|known| is_whole(known)) {
                    Some(known) => known.into(),
                    None => format!("{value}.unwrap_or_default()"),
                }
            }
            (Output::Document, Kind::Document) => format!("Some({code})"),
            (Output::Document, Kind::Object) => format!("Some({code}.to_object())"),
            (Output::Document, Kind::Item | Kind::Json | Kind::Optional | Kind::Owned) => {
                format!("{code}.object()")
            }
            (Output::Task, _) => format!("{}.prop(\"output\").to_object()", self.reference(term)?),
            (Output::OptionalString, Kind::Text) => format!("Some({})", self.string(term)?),
            (
                Output::OptionalString,
                Kind::Entry | Kind::Json | Kind::Owned | Kind::Scalar | Kind::Header | Kind::Item,
            ) => format!("{code}.string()"),
            (Output::String, Kind::Text) => self.string(term)?,
            (
                Output::String,
                Kind::Entry | Kind::Item | Kind::Json | Kind::Owned | Kind::Scalar,
            ) if self.is_entry => format!("{code}.to_text()"),
            (Output::Headers, Kind::Headers) => code.clone(),
            (Output::Options, _) => format!("list_of({})", self.by_reference(term)?),
            (Output::Emails, _) if code == "args.emails.listed()" => "args.emails".into(),
            (Output::Emails, _) => format!("emails_of({})", self.by_reference(term)?),
            (Output::Slugs, _) => format!("Some(list_of({}))", self.by_reference(term)?),
            (Output::Unit, _) => return stop("returns a value"),
            _ => return stop("returns a value of an unclear type"),
        };
        Ok(self.leaf(code))
    }

    pub fn string(&mut self, term: &Term) -> Result<String> {
        let is_owned = ["format!", "{\n"]
            .iter()
            .any(|start| term.code.starts_with(start));
        match is_owned || term.code.contains(".t(") {
            true => Ok(term.code.clone()),
            false => self.text(term),
        }
    }

    fn parts(&mut self, object: &ObjectExpression<'a>, output: Output) -> Result<String> {
        let mut parts = Vec::new();
        for property in self.properties(object)? {
            let Property::Value(key, value) = property else {
                return stop("returns an object with other properties");
            };
            let term = match (output, key.as_str()) {
                (Output::AfterError, "status") => {
                    parts.push(format!("status: Some({})", self.status(value)?));
                    continue;
                }
                _ => self.value(value)?,
            };
            if term.kind == Kind::Undefined
                || term.kind == Kind::Constant && term.constant.is_null()
            {
                continue;
            }
            parts.push(match (output, key.as_str(), term.kind) {
                (Output::AfterError, "response", _) => {
                    format!("response: {}.object()", self.json_option(&term, true)?)
                }
                (Output::Strategy, "responseHeaders", Kind::Headers) if term.is_place => {
                    format!("response_headers: Some({}.clone())", term.code)
                }
                (Output::Strategy, "responseHeaders", Kind::Headers) => {
                    format!("response_headers: Some({})", term.code)
                }
                (Output::Strategy, "user", _) => format!("user: {}", self.user_of(&term)?),
                _ => return stop(format!("returns `{key}`")),
            });
        }
        let name = match output {
            Output::Strategy => "AuthStrategyResult",
            _ => "AfterErrorResult",
        };
        if !(parts.len() == 2 && output == Output::Strategy) {
            parts.push(format!("..{name}::default()"));
        }
        let code = match parts.len() {
            1 => format!("{name}::default()"),
            _ => format!("{name} {{ {} }}", parts.join(", ")),
        };
        Ok(match output {
            Output::Strategy => code,
            _ => format!("Some({code})"),
        })
    }

    pub fn filter(&mut self, object: &ObjectExpression<'a>) -> Result<String> {
        let mut filters = Vec::new();
        for property in self.properties(object)? {
            let Property::Value(path, constraint) = property else {
                return stop("spreads a filter");
            };
            match (path.as_str(), constraint.get_inner_expression()) {
                ("and" | "or", Expression::ArrayExpression(items)) => {
                    let mut own = Vec::new();
                    for item in &items.elements {
                        let Some(item) = item.as_expression() else {
                            return stop("computes a filter");
                        };
                        own.push(match item.get_inner_expression() {
                            Expression::ObjectExpression(object) => self.filter(object)?,
                            _ => {
                                let term = self.value(item)?;
                                let code = match term.kind {
                                    Kind::Access => self.reference(&term)?,
                                    _ => self.document(&term)?,
                                };
                                format!("Where::from({code})")
                            }
                        });
                    }
                    let method = match path.as_str() {
                        "and" => "all_of",
                        _ => "any_of",
                    };
                    filters.push(format!("Where::{method}([{}])", own.join(", ")));
                }
                ("and" | "or", _) => return stop("computes a filter"),
                (_, Expression::ObjectExpression(operators)) => {
                    for operator in self.properties(operators)? {
                        let Property::Value(operator, operand) = operator else {
                            return stop("spreads a filter");
                        };
                        let term = self.value(operand)?;
                        if term.kind == Kind::Constant {
                            let mut inner = serde_json::Map::new();
                            inner.insert(operator, term.constant);
                            let mut outer = serde_json::Map::new();
                            outer.insert(path.clone(), inner.into());
                            filters.push(filter(&outer.into()));
                            continue;
                        }
                        let method = match operator.as_str() {
                            "in" => "is_in",
                            "equals" | "contains" | "not_equals" | "all" | "not_in" | "exists"
                            | "greater_than" | "greater_than_equal" | "less_than"
                            | "less_than_equal" | "like" | "not_like" => operator.as_str(),
                            _ => return stop(format!("filters with `{operator}`")),
                        };
                        let operand = match term.kind {
                            Kind::Text if term.is_place => format!("{}.clone()", term.code),
                            Kind::Text | Kind::Bool => term.code.clone(),
                            Kind::Item if !term.is_place => term.code.clone(),
                            _ => self.json_option(&term, false)?,
                        };
                        filters.push(format!("field({}).{method}({operand})", quote(&path)));
                    }
                }
                _ => return stop("computes a filter"),
            }
        }
        let mut filters = filters.into_iter();
        let Some(first) = filters.next() else {
            return Ok("Where::default()".into());
        };
        Ok(filters.fold(first, |all, filter| format!("{all}.and({filter})")))
    }
}

pub fn as_result(code: &str) -> String {
    match code.strip_suffix('?').filter(|own| is_single(own)) {
        Some(own) => own.into(),
        None => format!("Ok({})", bare(code)),
    }
}

fn is_single(code: &str) -> bool {
    let mut depth = 0;
    !code.starts_with(['!', '-', '&'])
        && code.chars().all(|letter| {
            depth += match letter {
                '(' | '{' | '[' => 1,
                ')' | '}' | ']' => -1,
                _ => 0,
            };
            depth > 0 || !letter.is_whitespace()
        })
}

pub fn constant_json(value: &Value) -> String {
    match value {
        Value::Object(_) | Value::Array(_) => format!("json!({})", crate::rust::json(value)),
        value => constant_code(value),
    }
}
