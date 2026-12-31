use oxc::ast::{
    AstKind,
    ast::{
        Argument, ArrayExpression, AssignmentTarget, CallExpression, Class, ClassElement,
        Expression, IdentifierReference, NewExpression, ObjectPropertyKind, Statement,
        StaticMemberExpression,
    },
};
use oxc::span::GetSpan;
use oxc::syntax::operator::{AssignmentOperator, LogicalOperator};
use serde_json::Value;

use super::{
    Body, ERROR_PARTS, Kind, Local, Result, Sink, Term, Translator,
    callbacks::only_expressions,
    calls::MAX_DEPTH,
    functions::Given,
    is_whole, snake, source_of, stop,
    values::{Property, is_only_for_need},
};
use crate::{
    json,
    project::{FileId, Resolved},
    rust::quote,
};

const CAUSE: &str = "Document::new().with(\"cause\", ";
const GLOBAL: &[&str] = &["Error", "RangeError", "SyntaxError", "TypeError"];
const LEAVES: &[&str] = &[
    "AuthenticationError",
    "ErrorDeletingFile",
    "FileRetrievalError",
    "FileUploadError",
    "Forbidden",
    "Locked",
    "LockedAuth",
    "MissingFile",
    "NotFound",
    "QueryError",
    "UnauthorizedError",
    "UnverifiedEmail",
    "ValidationError",
];

fn is_cause(property: &ObjectPropertyKind<'_>) -> bool {
    matches!(property, ObjectPropertyKind::ObjectProperty(own)
        if json::key(&own.key).as_deref() == Some("cause"))
}

struct Thrown {
    class: Option<String>,
    name: String,
    message: Term,
    status: Term,
    data: Term,
    is_public: Term,
    is_operational: bool,
    others: Vec<(String, Term)>,
}

impl Thrown {
    fn set(&mut self, key: &str, term: Term) {
        match key {
            "data" => self.data = term,
            "isPublic" => self.is_public = term,
            "message" => self.message = term,
            "name" => {
                if let Some(name) = term.constant.as_str() {
                    self.name = name.into();
                }
            }
            "status" => self.status = term,
            _ if ERROR_PARTS.contains(&key) => {
                self.others.retain(|(own, _)| own != key);
                self.others.push((key.into(), term));
            }
            _ => {}
        }
    }
}

impl<'a> Translator<'_, 'a> {
    pub fn error(&mut self, expression: &Expression<'a>) -> Result<String> {
        if self.is_gap(expression) {
            return Ok("unknown".into());
        }
        let error = self.error_of(expression);
        error.map_err(|stop| self.placed(stop, expression))
    }

    pub fn error_part(&self, term: &Term) -> Result<String> {
        let is_given = self.given.get(&term.code) == Some(&Given::Failure);
        let method = match self.sink {
            Some(Sink::Cause) => "error_cause",
            Some(Sink::Log) => "error_text",
            Some(Sink::Json) => "error_json",
            None if term.kind == Kind::SchemaError && !is_given => "error_json",
            None if term.known == Value::Bool(true) => "error_value",
            None => return stop(format!("uses `{}` as a value", term.code)),
        };
        Ok(format!("{}.{method}()", term.code))
    }

    pub fn error_view(&self, term: &Term) -> Term {
        match term.kind {
            Kind::Error if term.known == Value::Bool(true) => {
                Term::new(format!("{}.error_value()", term.code), Kind::Owned)
            }
            _ => term.clone(),
        }
    }

    pub fn is_failed_result(&self, member: &StaticMemberExpression<'a>) -> bool {
        let source = self.project.files[self.file].source;
        if member.property.name != "reason" || !source.contains("allSettled") {
            return false;
        }
        let object = member
            .object
            .get_inner_expression()
            .span()
            .source_text(source);
        ["'", "\""].iter().any(|quote| {
            ["=== ", "!== "].iter().any(|test| {
                ["fulfilled", "rejected"].iter().any(|state| {
                    source.contains(&format!("{object}.status {test}{quote}{state}{quote}"))
                })
            })
        })
    }

    pub fn makes_error(&self, callee: &Expression<'a>) -> bool {
        let Expression::Identifier(name) = callee.get_inner_expression() else {
            return false;
        };
        let place = self
            .symbol(name)
            .map(|own| self.project.resolve(self.file, own));
        match place {
            None => GLOBAL.contains(&name.name.as_str()),
            Some(place) => self.is_error_class(&place, 0),
        }
    }

    fn is_error_class(&self, place: &Resolved, depth: usize) -> bool {
        let (file, symbol) = match place {
            Resolved::Package(package, name) => {
                return package == "payload"
                    && (LEAVES.contains(&&**name) || name.ends_with("Error"));
            }
            Resolved::Local(file, symbol) => (*file, *symbol),
            _ => return false,
        };
        let semantic = &self.project.files[file].semantic;
        let AstKind::Class(class) = semantic.symbol_declaration(symbol).kind() else {
            return false;
        };
        let base = class.heritage.as_ref().map(|base| &base.expression);
        let Some(Expression::Identifier(base)) = base else {
            return false;
        };
        match semantic
            .scoping()
            .get_reference(base.reference_id())
            .symbol_id()
        {
            None => GLOBAL.contains(&base.name.as_str()),
            Some(symbol) => {
                let base = self.project.resolve(file, symbol);
                depth < MAX_DEPTH && self.is_error_class(&base, depth + 1)
            }
        }
    }

    pub fn set_error_part(
        &mut self,
        error: &Term,
        key: &str,
        value: &Expression<'a>,
    ) -> Result<String> {
        let sink = match key {
            "cause" => Sink::Cause,
            "data" | "errors" | "isPublic" => return stop(format!("sets `{key}` of an error")),
            _ => Sink::Json,
        };
        let value = self.poured(Some(sink), |own| {
            let value = own.value(value)?;
            own.by_reference(&value)
        })?;
        self.changed.insert(error.code.clone());
        Ok(format!("{}.set_part({}, {value});", error.code, quote(key)))
    }

    fn assigned_error(&mut self, call: &CallExpression<'a>) -> Result<Option<String>> {
        let arguments = only_expressions(&call.arguments).unwrap_or_default();
        let [first, parts] = arguments.as_slice() else {
            return Ok(None);
        };
        let (Expression::NewExpression(new), Expression::ObjectExpression(parts)) =
            (first.get_inner_expression(), parts.get_inner_expression())
        else {
            return Ok(None);
        };
        let Expression::Identifier(name) = &new.callee else {
            return Ok(None);
        };
        if self.snippet(&call.callee) != "`Object.assign`" || !self.makes_error(&new.callee) {
            return Ok(None);
        }
        let given = self.given(&new.arguments)?;
        let mut thrown = self.thrown(name, given)?;
        for property in self.properties(parts)? {
            let Property::Value(key, value) = property else {
                return stop("spreads an object into an error");
            };
            let value = self.value(value)?;
            if key == "name" && !value.constant.is_string() {
                return stop("computes the name of an error");
            }
            thrown.set(&key, value);
        }
        self.thrown_code(thrown).map(Some)
    }

    fn error_of(&mut self, expression: &Expression<'a>) -> Result<String> {
        match expression.get_inner_expression() {
            Expression::ConditionalExpression(own) => {
                let test = self.condition(&own.test)?;
                return match test.as_constant() {
                    Some(true) => self.error(&own.consequent),
                    Some(false) => self.error(&own.alternate),
                    None => Ok(format!(
                        "if {} {{\n{}\n}} else {{\n{}\n}}",
                        test.into_test(),
                        self.error(&own.consequent)?,
                        self.error(&own.alternate)?
                    )),
                };
            }
            Expression::CallExpression(call) => {
                if let Some(error) = self.assigned_error(call)? {
                    return Ok(error);
                }
                let term = self.value(expression)?;
                return match term.kind {
                    Kind::Error => Ok(term.code),
                    _ => stop("throws an unknown error"),
                };
            }
            Expression::AwaitExpression(_) => {
                let term = self.value(expression)?;
                return match term.kind {
                    Kind::Error => Ok(term.code),
                    _ => stop("throws an unknown error"),
                };
            }
            _ => {}
        }
        if let Expression::Identifier(_) = expression.get_inner_expression() {
            let term = self.value(expression)?;
            return match term.kind {
                Kind::Error => Ok(term.code),
                Kind::Failure | Kind::SchemaError if self.is_lent(&term.code) => {
                    Ok(format!("{}.rethrown()", term.code))
                }
                Kind::Failure | Kind::SchemaError => Ok(format!(
                    "{}.unwrap_or_else(|| Error::internal(\"undefined\"))",
                    term.code
                )),
                _ => stop("throws an unknown error"),
            };
        }
        if let Expression::LogicalExpression(logical) = expression.get_inner_expression()
            && logical.operator != LogicalOperator::And
            && let Ok(term) = self.value(&logical.left)
            && term.kind == Kind::Failure
        {
            let other = self.error(&logical.right)?;
            return Ok(match is_only_for_need(&other) {
                true => format!(
                    "match {} {{\nSome(error) => error,\nNone => {other},\n}}",
                    term.code
                ),
                false => format!("{}.unwrap_or_else(|| {other})", term.code),
            });
        }
        if let Expression::StaticMemberExpression(member) = expression.get_inner_expression()
            && member.property.name == "reason"
            && let Ok(term) = self.value(expression)
            && matches!(term.kind, Kind::Json | Kind::Owned)
        {
            return Ok(format!("error_from({})", self.by_reference(&term)?));
        }
        if let Expression::StaticMemberExpression(_) = expression.get_inner_expression()
            && let Ok(term) = self.value(expression)
            && matches!(term.kind, Kind::Error | Kind::SchemaError)
        {
            if term.kind == Kind::Error && !term.is_place {
                return Ok(term.code);
            }
            if self.is_lent(&term.code) || term.kind == Kind::Error {
                return Ok(format!("{}.rethrown()", term.code));
            }
            return Ok(format!(
                "{}.unwrap_or_else(|| Error::internal(\"undefined\"))",
                term.code
            ));
        }
        let Expression::NewExpression(new) = expression.get_inner_expression() else {
            return stop("throws an unknown error");
        };
        let Expression::Identifier(name) = &new.callee else {
            return stop("throws an unknown error");
        };
        let own_name = self.package_function(&new.callee);
        let own_name = own_name.as_deref().unwrap_or(&name.name);
        match own_name {
            "Forbidden" | "NotFound" | "UnauthorizedError" => {
                let method = snake(own_name.trim_end_matches("Error"));
                let i18n = self.language(new.arguments.first())?;
                return Ok(format!("Error::{method}({i18n})"));
            }
            "ValidationError" => return self.validation_error(new),
            _ => {}
        }
        let given = self.given(&new.arguments)?;
        if own_name == "JobCancelledError" {
            let message = given.into_iter().next().unwrap_or_else(Term::undefined);
            let message = self.message_text(&message)?;
            return Ok(format!("Error::job_cancelled({message})"));
        }
        let thrown = self.thrown(name, given)?;
        self.thrown_code(thrown)
    }

    fn given(&mut self, arguments: &[Argument<'a>]) -> Result<Vec<Term>> {
        let mut given = Vec::new();
        for argument in arguments {
            let Some(argument) = argument.as_expression() else {
                return stop("spreads a list");
            };
            let sink = match argument.get_inner_expression() {
                Expression::ObjectExpression(own) if own.properties.iter().any(is_cause) => {
                    Some(Sink::Cause)
                }
                Expression::ObjectExpression(_) => Some(Sink::Json),
                _ => None,
            };
            given.push(self.poured(sink, |own| own.value(argument))?);
        }
        Ok(given)
    }

    fn thrown(&mut self, name: &IdentifierReference<'a>, given: Vec<Term>) -> Result<Thrown> {
        let symbol = self.symbol(name);
        let resolved = symbol.map(|symbol| self.project.resolve(self.file, symbol));
        if let Some(Resolved::Local(file, symbol)) = resolved
            && let AstKind::Class(class) = self.project.files[file]
                .semantic
                .symbol_declaration(symbol)
                .kind()
        {
            let mut thrown = self.custom_error(file, class, given)?;
            thrown.class = class.id.as_ref().map(|id| id.name.to_string());
            return Ok(thrown);
        }
        let name = match &resolved {
            Some(Resolved::Package(_, name)) => name,
            _ => name.name.as_str(),
        };
        let mut given = given.into_iter();
        let mut next = || given.next().unwrap_or_else(Term::undefined);
        match name {
            name if GLOBAL.contains(&name) => {
                let (message, options) = (next(), next());
                let mut others = Vec::new();
                if options.kind != Kind::Undefined {
                    let own = options.code.strip_prefix(CAUSE);
                    let own = own.and_then(|own| own.strip_suffix(')'));
                    let cause = match own.filter(|own| is_whole(own)) {
                        Some(cause) => Term::new(cause, Kind::Owned),
                        None => self.member(&options, "cause")?,
                    };
                    others.push(("cause".into(), cause));
                }
                Ok(Thrown {
                    class: None,
                    name: name.into(),
                    message,
                    status: Term::undefined(),
                    data: Term::undefined(),
                    is_public: Term::undefined(),
                    is_operational: false,
                    others,
                })
            }
            "APIError" => {
                let (message, status, data) = (next(), next(), next());
                let is_public = match (next(), status.kind, status.constant.as_u64()) {
                    (term, ..) if term.constant.is_boolean() => term,
                    (_, Kind::Undefined, _) => Term::constant(false.into()),
                    (_, _, Some(status)) => Term::constant((status != 500).into()),
                    (term, ..) => term,
                };
                Ok(Thrown {
                    class: None,
                    name: name.into(),
                    message,
                    status,
                    data,
                    is_public,
                    is_operational: true,
                    others: Vec::new(),
                })
            }
            _ => stop(format!("throws `{name}`")),
        }
    }

    fn custom_error(
        &mut self,
        file: FileId,
        class: &'a Class<'a>,
        given: Vec<Term>,
    ) -> Result<Thrown> {
        let name = class.id.as_ref().map_or("", |id| id.name.as_str());
        let unusual = || stop(format!("throws `{name}`"));
        let base = class.heritage.as_ref().map(|base| &base.expression);
        let Some(Expression::Identifier(base)) = base.map(Expression::get_inner_expression) else {
            return unusual();
        };
        if self.depth >= MAX_DEPTH {
            return unusual();
        }
        let mut inner = self.outside(file, &[]);
        let mut properties: Vec<(String, &'a Expression<'a>)> = Vec::new();
        let mut constructor = None;
        for element in &class.body.body {
            match element {
                ClassElement::PropertyDefinition(own) if !own.r#static => {
                    if let (Some(key), Some(value)) = (json::key(&own.key), &own.value) {
                        properties.push((key, value));
                    }
                }
                ClassElement::MethodDefinition(own) if own.kind.is_constructor() => {
                    constructor = source_of(AstKind::Function(&own.value));
                }
                _ => {}
            }
        }
        let Some(source) = constructor else {
            let mut thrown = inner.thrown(base, given)?;
            for (key, value) in properties {
                inner.set_part(&mut thrown, class, &key, value)?;
            }
            return Ok(thrown);
        };
        let mut given = given.into_iter();
        let mut thrown = None;
        for parameter in &source.parameters.items {
            let mut term = given.next().unwrap_or_else(Term::undefined);
            if let Some(default) = &parameter.initializer {
                term = inner.with_default(term, default, &parameter.pattern)?;
            }
            inner.bind(&parameter.pattern, Ok(term));
        }
        let Body::Statements(statements) = source.body else {
            return unusual();
        };
        for statement in statements {
            let Statement::ExpressionStatement(statement) = statement else {
                return unusual();
            };
            match (&statement.expression, &mut thrown) {
                (Expression::CallExpression(call), None) if call.callee.is_super() => {
                    let given = inner.given(&call.arguments)?;
                    let mut own = inner.thrown(base, given)?;
                    for (key, value) in &properties {
                        inner.set_part(&mut own, class, key, value)?;
                    }
                    for parameter in &source.parameters.items {
                        if parameter.accessibility.is_some() || parameter.readonly {
                            let name = parameter.pattern.get_binding_identifier();
                            let Some(name) = name else {
                                return unusual();
                            };
                            if let Some(Local::Term(term)) = inner.locals.get(&name.symbol_id()) {
                                own.set(&name.name, term.clone());
                            }
                        }
                    }
                    thrown = Some(own);
                }
                (Expression::AssignmentExpression(assignment), Some(thrown))
                    if assignment.operator == AssignmentOperator::Assign =>
                {
                    let AssignmentTarget::StaticMemberExpression(member) = &assignment.left else {
                        return unusual();
                    };
                    if !matches!(member.object, Expression::ThisExpression(_)) {
                        return unusual();
                    }
                    inner.set_part(thrown, class, &member.property.name, &assignment.right)?;
                }
                (Expression::CallExpression(call), _)
                    if matches!(
                        inner.snippet(&call.callee).as_str(),
                        "`Error.captureStackTrace`" | "`Object.setPrototypeOf`"
                    ) => {}
                _ => return unusual(),
            }
        }
        thrown.map_or_else(unusual, Ok)
    }

    fn set_part(
        &mut self,
        thrown: &mut Thrown,
        class: &Class<'a>,
        key: &str,
        value: &Expression<'a>,
    ) -> Result<()> {
        if !matches!(key, "data" | "isPublic" | "message" | "name" | "status")
            && !ERROR_PARTS.contains(&key)
        {
            return Ok(());
        }
        let is_own_name = matches!(
            self.snippet(value).as_str(),
            "`this.constructor.name`" | "`new.target.name`"
        );
        let term = match &class.id {
            Some(id) if is_own_name => Term::constant(id.name.as_str().into()),
            _ => self.value(value)?,
        };
        if key == "name" && !term.constant.is_string() {
            return stop("computes the name of an error");
        }
        thrown.set(key, term);
        Ok(())
    }

    fn message_text(&mut self, message: &Term) -> Result<String> {
        Ok(match (&message.constant, message.kind) {
            (_, Kind::Undefined) => quote(""),
            (Value::String(message), _) => quote(message),
            (_, Kind::Text) if message.is_place => format!("{}.clone()", message.code),
            (_, Kind::Text) => message.code.clone(),
            _ => self.text(message)?,
        })
    }

    fn thrown_code(&mut self, thrown: Thrown) -> Result<String> {
        let message = self.message_text(&thrown.message)?;
        let status = match thrown.status.kind {
            Kind::Undefined => Some(500),
            _ => thrown.status.constant.as_u64(),
        };
        let mut code = match status {
            Some(500) => format!("Error::internal({message})"),
            Some(status) => format!(
                "Error::api({message}, StatusCode::{})",
                status_name(status)?
            ),
            None => {
                let status = self.by_reference(&thrown.status)?;
                format!("Error::api({message}, status_code({status})?)")
            }
        };
        if thrown.name != "APIError" {
            code.push_str(&format!(".with_name({})", quote(&thrown.name)));
        }
        let data = &thrown.data;
        let is_empty = match (data.kind, &data.constant) {
            (Kind::Undefined, _) => true,
            (Kind::Constant, data) => data.as_object().is_none_or(|data| data.is_empty()),
            _ => false,
        };
        if thrown.is_operational && !is_empty {
            let data = match data.kind {
                Kind::Constant => format!("json!({})", crate::rust::json(&data.constant)),
                Kind::Document => self.document(data)?,
                _ => {
                    let sink = Some(Sink::Json);
                    let data = self.poured(sink, |own| own.json_option(data, false))?;
                    format!("{data}.unwrap_or_default()")
                }
            };
            code.push_str(&format!(".with_data({data})"));
        }
        let is_public = &thrown.is_public;
        match (is_public.kind, is_public.constant.as_bool()) {
            (_, Some(is_public)) if status.is_none_or(|status| is_public != (status != 500)) => {
                code.push_str(&format!(".public({is_public})"));
            }
            (Kind::Constant | Kind::Undefined, _) => {}
            _ => return stop("computes if an error is public"),
        }
        let class = self.unnamed(&thrown);
        if class.is_some() || !thrown.others.is_empty() {
            let mut parts = Vec::new();
            parts.extend(class.map(|class| format!("\"class\": {}", quote(&class))));
            for (key, term) in &thrown.others {
                if term.kind == Kind::Undefined {
                    continue;
                }
                let sink = match key.as_str() {
                    "cause" => Sink::Cause,
                    _ => Sink::Json,
                };
                let part = self.poured(Some(sink), |own| own.json(term, false))?;
                parts.push(format!("{}: {part}", quote(key)));
            }
            code.push_str(&format!(".with_parts(json!({{ {} }}))", parts.join(", ")));
        }
        Ok(code)
    }

    fn unnamed(&self, thrown: &Thrown) -> Option<String> {
        if !matches!(thrown.name.as_str(), "APIError" | "Error") {
            return None;
        }
        let class = thrown.class.as_ref()?;
        let test = format!("instanceof {class}");
        let mut files = self.project.files.iter();
        files
            .any(|file| file.source.contains(&test))
            .then(|| class.clone())
    }

    pub fn is_error(&mut self, error: &Term, class: &Expression<'a>) -> Result<Option<String>> {
        if self
            .zod_name(class)
            .is_some_and(|name| name.ends_with("ZodError"))
        {
            return Ok(Some(match error.kind {
                Kind::Error => format!("{}.is(\"ZodError\")", error.code),
                _ => format!("{}.issues().is_some()", error.code),
            }));
        }
        let Expression::Identifier(class) = class.get_inner_expression() else {
            return Ok(None);
        };
        let Some(symbol) = self.symbol(class) else {
            return Ok(None);
        };
        let own = self.project.resolve(self.file, symbol);
        let name = match &own {
            Resolved::Package(package, name) if package == "payload" && name == "APIError" => {
                return Ok((error.kind == Kind::Error).then(|| self.is_api_error(error)));
            }
            Resolved::Package(package, name) if package == "payload" => {
                LEAVES.contains(&name.as_str()).then(|| name.clone())
            }
            Resolved::Local(..) if !self.is_extended(&own) => {
                let thrown = self.thrown(class, Vec::new())?;
                if let Some(class) = self.unnamed(&thrown) {
                    let class = quote(&class);
                    return Ok(Some(format!("{}.is_made_by({class})", error.code)));
                }
                Some(thrown.name)
            }
            _ => None,
        };
        Ok(name.map(|name| format!("{}.is({})", error.code, quote(&name))))
    }

    fn is_api_error(&self, error: &Term) -> String {
        let project = self.project;
        let mut names = Vec::new();
        for (id, file) in project.files.iter().enumerate() {
            for node in file.semantic.nodes().iter() {
                if let AstKind::Class(class) = node.kind()
                    && class.heritage.is_some()
                    && let Ok(own) = self.outside(id, &[]).custom_error(id, class, Vec::new())
                    && !own.is_operational
                    && own.name != "Error"
                {
                    names.push(quote(&own.name));
                }
            }
        }
        names.sort_unstable();
        names.dedup();
        let names = names.join(", ");
        format!("{}.is_api_error(&[{names}])", error.code)
    }

    fn is_extended(&self, class: &Resolved) -> bool {
        self.project.files.iter().enumerate().any(|(id, file)| {
            file.semantic.nodes().iter().any(|node| {
                let AstKind::Class(own) = node.kind() else {
                    return false;
                };
                let base = own.heritage.as_ref().map(|base| &base.expression);
                let Some(Expression::Identifier(base)) = base else {
                    return false;
                };
                let base = file.semantic.scoping().get_reference(base.reference_id());
                base.symbol_id()
                    .is_some_and(|base| self.project.resolve(id, base) == *class)
            })
        })
    }

    fn language(&mut self, translate: Option<&Argument<'a>>) -> Result<String> {
        match translate.and_then(Argument::as_expression) {
            Some(translate) => match self.value(translate)? {
                term if term.kind == Kind::Translate => Ok(format!("&{}", term.code)),
                _ => stop("throws an error in a computed language"),
            },
            None => Ok("&I18n::default()".into()),
        }
    }

    fn validation_error(&mut self, new: &NewExpression<'a>) -> Result<String> {
        let Some(Expression::ObjectExpression(options)) = new
            .arguments
            .first()
            .and_then(|options| options.as_expression())
            .map(Expression::get_inner_expression)
        else {
            return stop("throws an error with computed options");
        };
        let i18n = self.language(new.arguments.get(1))?;
        let (mut entity, mut id, mut errors) = ("None".into(), "None".into(), None);
        for property in self.properties(options)? {
            let Property::Value(key, value) = property else {
                return stop("throws an error with computed options");
            };
            match key.as_str() {
                "collection" | "global" => {
                    let term = self.value(value)?;
                    let slug = match (term.kind, term.constant.as_str()) {
                        (_, Some(slug)) => quote(slug),
                        (Kind::Scalar | Kind::Text, _) => {
                            let text = self.text(&term)?;
                            format!("&{}", text.strip_suffix(".to_string()").unwrap_or(&text))
                        }
                        _ => return stop("throws an error with computed options"),
                    };
                    let kind = if key == "global" {
                        "Global"
                    } else {
                        "Collection"
                    };
                    entity = format!("Some(Entity::{kind}({slug}))");
                }
                "errors" => errors = Some(value),
                "id" => {
                    let term = self.value(value)?;
                    id = match term.kind == Kind::Scalar && term.is_place {
                        true => format!("{}.as_ref()", term.code),
                        false => return stop("throws an error with computed options"),
                    };
                }
                "req" => {}
                _ => return stop("throws an error with computed options"),
            }
        }
        let Some(errors) = errors else {
            return stop("throws an error with computed options");
        };
        let fields = match errors.get_inner_expression() {
            Expression::ArrayExpression(list)
                if list
                    .elements
                    .iter()
                    .all(|error| error.as_expression().is_some_and(is_object)) =>
            {
                self.field_errors(list)?
            }
            _ => {
                let errors = self.value(errors)?;
                format!("field_errors({})", self.by_reference(&errors)?)
            }
        };
        Ok(format!(
            "Error::validation({i18n}, {entity}, {id}, {fields})"
        ))
    }

    fn field_errors(&mut self, errors: &ArrayExpression<'a>) -> Result<String> {
        let mut fields = Vec::new();
        for error in &errors.elements {
            let Some(Expression::ObjectExpression(error)) =
                error.as_expression().map(Expression::get_inner_expression)
            else {
                return stop("throws an error with computed options");
            };
            let (mut path, mut message) = (None, None);
            for property in self.properties(error)? {
                match property {
                    Property::Value(key, value) if key == "message" => message = Some(value),
                    Property::Value(key, value) if key == "path" => path = Some(value),
                    _ => return stop("throws an error with computed options"),
                }
            }
            let (Some(path), Some(message)) = (path, message) else {
                return stop("throws an error with computed options");
            };
            let (path, message) = (self.value(path)?, self.value(message)?);
            let (path, message) = (self.by_reference(&path)?, self.by_reference(&message)?);
            fields.push(format!("field_error({path}, {message})"));
        }
        Ok(format!("vec![{}]", fields.join(", ")))
    }
}

fn is_object(expression: &Expression<'_>) -> bool {
    matches!(
        expression.get_inner_expression(),
        Expression::ObjectExpression(_)
    )
}

pub fn status_name(status: u64) -> Result<&'static str> {
    Ok(match status {
        200 => "OK",
        201 => "CREATED",
        202 => "ACCEPTED",
        203 => "NON_AUTHORITATIVE_INFORMATION",
        204 => "NO_CONTENT",
        205 => "RESET_CONTENT",
        206 => "PARTIAL_CONTENT",
        207 => "MULTI_STATUS",
        301 => "MOVED_PERMANENTLY",
        302 => "FOUND",
        303 => "SEE_OTHER",
        304 => "NOT_MODIFIED",
        307 => "TEMPORARY_REDIRECT",
        308 => "PERMANENT_REDIRECT",
        400 => "BAD_REQUEST",
        401 => "UNAUTHORIZED",
        403 => "FORBIDDEN",
        402 => "PAYMENT_REQUIRED",
        404 => "NOT_FOUND",
        405 => "METHOD_NOT_ALLOWED",
        406 => "NOT_ACCEPTABLE",
        408 => "REQUEST_TIMEOUT",
        409 => "CONFLICT",
        410 => "GONE",
        412 => "PRECONDITION_FAILED",
        413 => "PAYLOAD_TOO_LARGE",
        415 => "UNSUPPORTED_MEDIA_TYPE",
        418 => "IM_A_TEAPOT",
        416 => "RANGE_NOT_SATISFIABLE",
        422 => "UNPROCESSABLE_ENTITY",
        423 => "LOCKED",
        424 => "FAILED_DEPENDENCY",
        425 => "TOO_EARLY",
        426 => "UPGRADE_REQUIRED",
        428 => "PRECONDITION_REQUIRED",
        429 => "TOO_MANY_REQUESTS",
        500 => "INTERNAL_SERVER_ERROR",
        501 => "NOT_IMPLEMENTED",
        502 => "BAD_GATEWAY",
        503 => "SERVICE_UNAVAILABLE",
        504 => "GATEWAY_TIMEOUT",
        507 => "INSUFFICIENT_STORAGE",
        _ => return stop(format!("uses the unusual status {status}")),
    })
}
