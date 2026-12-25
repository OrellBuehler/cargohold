use oxc::ast::ast::{Expression, LogicalOperator, ObjectExpression, UnaryOperator};
use serde_json::Value;

use super::{
    Kind, Part, Result, Stop, Term, Translator, part, stop,
    values::{Property, constant_code, constant_value},
};
use crate::{emit::filter, rust::quote, shapes::Signature};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Access,
    AccessCondition,
    Condition,
    Document,
    DefaultOperation,
    DefaultResult,
    FieldValue,
    Headers,
    OptionalString,
    OptionalWhere,
    Response,
    String,
    Task,
    Unit,
    Validity,
    Value,
}

impl Output {
    pub fn candidates(signature: &Signature) -> &'static [Self] {
        match signature.output {
            "Access" => &[Self::AccessCondition, Self::Access],
            "bool" => &[Self::Condition],
            "Validity" => &[Self::Validity],
            "FieldHookOutput" => &[Self::FieldValue],
            "HeaderMap" => &[Self::Headers],
            "Option<Document>" => &[Self::Document],
            "Option<OperationArgs>" => &[Self::DefaultOperation],
            "Option<OperationResult>" => &[Self::DefaultResult],
            "Option<String>" => &[Self::OptionalString],
            "Option<Where>" => &[Self::OptionalWhere],
            "Response" => &[Self::Response],
            "String" => &[Self::String],
            "TaskOutput" => &[Self::Task],
            "Value" => &[Self::Value],
            "()" => &[Self::Unit],
            _ => &[],
        }
    }

    pub fn rust(self) -> &'static str {
        match self {
            Self::Access => "Access",
            Self::AccessCondition | Self::Condition => "bool",
            Self::Document => "Option<Document>",
            Self::DefaultOperation => "Option<OperationArgs>",
            Self::DefaultResult => "Option<OperationResult>",
            Self::FieldValue => "Option<Value>",
            Self::Headers => "HeaderMap",
            Self::OptionalString => "Option<String>",
            Self::OptionalWhere => "Option<Where>",
            Self::Response => "Response",
            Self::String => "String",
            Self::Task => "TaskOutput",
            Self::Unit => "()",
            Self::Validity => "Validity",
            Self::Value => "Value",
        }
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn leaf(&self, code: impl Into<String>) -> String {
        match self.mode.throws {
            true => format!("Ok({})", code.into()),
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
        if output == Output::FieldValue && self.mode.fills_output {
            return Ok(self.leaf("output"));
        }
        if let (Output::Document, Some(place)) = (output, &self.mode.kept) {
            return Ok(self.leaf(format!("Some({place})")));
        }
        Ok(self.leaf(match output {
            Output::Access => "Access::Deny",
            Output::AccessCondition | Output::Condition => "false",
            Output::Document
            | Output::DefaultOperation
            | Output::DefaultResult
            | Output::FieldValue
            | Output::OptionalString
            | Output::OptionalWhere => "None",
            Output::Headers => "headers",
            Output::Task => "Document::new()",
            Output::Unit => "()",
            Output::Validity => "Validity::Valid",
            Output::Value => "Value::Null",
            Output::Response | Output::String => return stop("may return nothing"),
        }))
    }

    pub fn output(&mut self, expression: &Expression<'a>, output: Output) -> Result<String> {
        let expression = match expression.get_inner_expression() {
            Expression::AwaitExpression(awaited) => &awaited.argument,
            inner => inner,
        };
        if let Expression::NewExpression(new) = expression.get_inner_expression()
            && let Some((time, value)) = self.delayed(new)
        {
            let time = self.value(time)?;
            let time = self.sleep_for(&time)?.code;
            let value = match value {
                Some(value) => self.output(value, output)?,
                None => self.nothing(output)?,
            };
            return Ok(format!("{{\n{time};\n{value}\n}}"));
        }
        match part(expression) {
            Some(Part::Call(call)) if self.has_steps(call) => self.delegated(call, output),
            _ => self.direct(expression, output),
        }
    }

    fn direct(&mut self, expression: &Expression<'a>, output: Output) -> Result<String> {
        if output == Output::Condition {
            let condition = self.condition(expression)?.into_code();
            return Ok(self.leaf(condition));
        }
        if output == Output::AccessCondition && self.is_boolean(expression) {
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
                    test.into_code()
                ));
            }
            Expression::LogicalExpression(logical)
                if logical.operator == LogicalOperator::And
                    && matches!(output, Output::Access | Output::AccessCondition) =>
            {
                let test = self.condition(&logical.left)?;
                if output == Output::AccessCondition {
                    if !self.is_boolean(&logical.right) {
                        return stop("returns a value that is not a boolean");
                    }
                    let right = self.condition(&logical.right)?;
                    return Ok(self.leaf(test.and(right).into_code()));
                }
                let yes = self.output(&logical.right, output)?;
                let no = self.nothing(output)?;
                return Ok(format!(
                    "if {} {{ {yes} }} else {{ {no} }}",
                    test.into_code()
                ));
            }
            Expression::LogicalExpression(logical)
                if logical.operator == LogicalOperator::Or
                    && matches!(output, Output::Access | Output::Validity)
                    && self.is_boolean(&logical.left) =>
            {
                let test = self.condition(&logical.left)?;
                let yes = self.constant(output, &Value::Bool(true))?;
                let no = self.output(&logical.right, output)?;
                return Ok(match test.as_constant() {
                    Some(true) => yes,
                    Some(false) => no,
                    None => format!("if {} {{ {yes} }} else {{ {no} }}", test.into_code()),
                });
            }
            Expression::ObjectExpression(object)
                if matches!(output, Output::Access | Output::OptionalWhere) =>
            {
                let filter = self.filter(object)?;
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
        let term = self.value(expression)?;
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
            (Output::Validity, Value::Bool(true)) => "Validity::Valid".into(),
            (Output::Validity, Value::String(text)) => format!("Validity::from({})", quote(text)),
            (Output::FieldValue, value) => {
                self.field_value(format!("Some({})", constant_value(value)))
            }
            (Output::Value, value) => constant_value(value),
            (Output::Document | Output::OptionalString | Output::OptionalWhere, Value::Null) => {
                "None".into()
            }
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

    fn returned(&mut self, term: &Term, output: Output) -> Result<String> {
        let is_effect = output == Output::Unit || term.kind == Kind::Undefined;
        if is_effect && term.code.contains(".await") {
            let nothing = self.nothing(output)?;
            return Ok(format!("{{\n{};\n{nothing}\n}}", term.code));
        }
        match term.kind {
            Kind::Constant => {
                let constant = term.constant.clone();
                return self.constant(output, &constant);
            }
            Kind::Undefined => return self.nothing(output),
            _ => {}
        }
        let code = &term.code;
        let code = match (output, term.kind) {
            (Output::DefaultOperation, _) if code == "args.args" => "None".into(),
            (Output::DefaultResult, _) if code == "args.result" => "None".into(),
            (Output::Access, Kind::Bool) if code.starts_with('!') => format!("({code}).into()"),
            (Output::Access, Kind::Bool) => format!("{code}.into()"),
            (Output::Validity, Kind::Text) => format!("Validity::from({code})"),
            (Output::FieldValue, _) => {
                let value = self.json_option(term, true)?;
                self.field_value(value)
            }
            (Output::Value, Kind::Bool | Kind::Text | Kind::Document) => {
                format!("Value::from({code})")
            }
            (Output::Value, _) => format!("{}.unwrap_or_default()", self.json_option(term, true)?),
            (Output::Document, Kind::Document) => format!("Some({code})"),
            (Output::Document, Kind::Object) => format!("Some({code}.to_object())"),
            (Output::Task, _) => format!("{}.prop(\"output\").to_object()", self.reference(term)?),
            (Output::OptionalString, Kind::Text) => format!("Some({})", self.string(term)?),
            (
                Output::OptionalString,
                Kind::Json | Kind::Owned | Kind::Scalar | Kind::Header | Kind::Item,
            ) => format!("{code}.string()"),
            (Output::String, Kind::Text) => self.string(term)?,
            (Output::Headers, Kind::Headers) => code.clone(),
            (Output::Unit, _) => return stop("returns a value"),
            _ => return stop("returns a value of an unclear type"),
        };
        Ok(self.leaf(code))
    }

    fn string(&mut self, term: &Term) -> Result<String> {
        match term.code.starts_with("format!") || term.code.contains(".t(") {
            true => Ok(term.code.clone()),
            false => self.text(term),
        }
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
                        match item.as_expression().map(Expression::get_inner_expression) {
                            Some(Expression::ObjectExpression(object)) => {
                                own.push(self.filter(object)?);
                            }
                            _ => return stop("computes a filter"),
                        }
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

    fn response(&mut self, expression: &Expression<'a>) -> Result<String> {
        if let Expression::AwaitExpression(awaited) = expression.get_inner_expression() {
            return self.response(&awaited.argument);
        }
        if !self.mode.throws {
            return Err(Stop::Throws);
        }
        let Some(Part::Call(call)) = part(expression) else {
            return stop(format!("returns {}", self.snippet(expression)));
        };
        let is_json = self.snippet(&call.callee) == "`Response.json`";
        let (true, Some(body)) = (
            is_json,
            call.arguments.first().and_then(|body| body.as_expression()),
        ) else {
            return stop(format!("returns {}", self.snippet(expression)));
        };
        let body = self.value(body)?;
        let mut status = "OK".to_string();
        if let Some(options) = call
            .arguments
            .get(1)
            .and_then(|options| options.as_expression())
        {
            let options = self.value(options)?;
            let Value::Object(options) = &options.constant else {
                return stop("computes the options of a response");
            };
            if options.keys().any(|key| key != "status") {
                return stop("sets the headers of a response");
            }
            status = match options.get("status").and_then(Value::as_u64) {
                Some(200) => "OK",
                Some(201) => "CREATED",
                Some(400) => "BAD_REQUEST",
                Some(401) => "UNAUTHORIZED",
                Some(403) => "FORBIDDEN",
                Some(404) => "NOT_FOUND",
                Some(500) => "INTERNAL_SERVER_ERROR",
                _ => return stop("sets an unusual status"),
            }
            .into();
        }
        let body = match body.kind {
            Kind::Constant => format!("&{}", constant_json(&body.constant)),
            _ if body.is_place => format!("&{}", self.reference(&body)?),
            Kind::Json => body.code,
            _ => format!("&{}", self.reference(&body)?),
        };
        Ok(format!("json_response(StatusCode::{status}, {body})"))
    }
}

fn constant_json(value: &Value) -> String {
    match value {
        Value::Object(_) | Value::Array(_) => format!("json!({})", crate::rust::json(value)),
        value => constant_code(value),
    }
}
