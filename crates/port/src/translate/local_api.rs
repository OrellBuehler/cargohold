use oxc::ast::ast::{Argument, CallExpression, Expression};
use serde_json::Value;

use super::{
    Kind, Result, Term, Translator,
    members::{AUTHENTICATED, BULK, COUNT, DISTINCT, LOGIN, PAGE},
    stop,
    values::Property,
};
use crate::{
    emit::filter,
    rust::{json as json_code, quote, snake},
};

struct Method {
    name: &'static str,
    args: &'static str,
    takes: &'static [&'static str],
    result: Kind,
}

const fn method(
    name: &'static str,
    args: &'static str,
    takes: &'static [&'static str],
    result: Kind,
) -> Method {
    Method {
        name,
        args,
        takes,
        result,
    }
}

fn known(name: &str, has_id: bool) -> Option<Method> {
    use Kind::{Document, Fields, Optional};
    const COLLECTION: &[&str] = &["collection"];
    const DATA: &[&str] = &["collection", "data"];
    const ID: &[&str] = &["collection", "id"];
    const GLOBAL: &[&str] = &["slug"];
    Some(match (name, has_id) {
        ("count", _) => method("count", "Count", COLLECTION, Fields(COUNT)),
        ("countGlobalVersions", _) => method(
            "count_global_versions",
            "CountGlobalVersions",
            &["global"],
            Fields(COUNT),
        ),
        ("countVersions", _) => {
            method("count_versions", "CountVersions", COLLECTION, Fields(COUNT))
        }
        ("create", _) => method("create", "Create", DATA, Document),
        ("delete", true) => method("delete_by_id", "DeleteById", ID, Document),
        ("delete", false) => method("delete", "Delete", COLLECTION, Fields(BULK)),
        ("duplicate", _) => method("duplicate", "Duplicate", ID, Document),
        ("find", _) => method("find", "Find", COLLECTION, Fields(PAGE)),
        ("findByID", _) => method("find_by_id", "FindById", ID, Optional),
        ("findDistinct", _) => method(
            "find_distinct",
            "FindDistinct",
            &["collection", "field"],
            Fields(DISTINCT),
        ),
        ("findGlobal", _) => method("find_global", "FindGlobal", GLOBAL, Optional),
        ("findGlobalVersionByID", _) => method(
            "find_global_version_by_id",
            "FindGlobalVersionById",
            &["slug", "id"],
            Optional,
        ),
        ("findGlobalVersions", _) => method(
            "find_global_versions",
            "FindGlobalVersions",
            GLOBAL,
            Fields(PAGE),
        ),
        ("findVersionByID", _) => method("find_version_by_id", "FindVersionById", ID, Optional),
        ("findVersions", _) => method("find_versions", "FindVersions", COLLECTION, Fields(PAGE)),
        ("forgotPassword", _) => method("forgot_password", "ForgotPassword", DATA, Kind::Scalar),
        ("login", _) => method("login", "Login", DATA, Fields(LOGIN)),
        ("resetPassword", _) => method("reset_password", "ResetPassword", DATA, Fields(LOGIN)),
        ("restoreGlobalVersion", _) => method(
            "restore_global_version",
            "RestoreGlobalVersion",
            &["slug", "id"],
            Document,
        ),
        ("restoreVersion", _) => method("restore_version", "RestoreVersion", ID, Document),
        ("unlock", _) => method("unlock", "Unlock", DATA, Kind::Bool),
        ("update", true) => method(
            "update_by_id",
            "UpdateById",
            &["collection", "id", "data"],
            Document,
        ),
        ("update", false) => method("update", "Update", DATA, Fields(BULK)),
        ("verifyEmail", _) => method(
            "verify_email",
            "VerifyEmail",
            &["collection", "token"],
            Kind::Bool,
        ),
        ("updateGlobal", _) => method("update_global", "UpdateGlobal", &["slug", "data"], Document),
        _ => return None,
    })
}

fn selected(select: &Value) -> String {
    format!("Select(document! {})", json_code(select))
}

fn selects(populate: &Value) -> Option<Vec<String>> {
    let selects = populate.as_object()?.iter();
    selects
        .map(|(slug, select)| {
            let code = format!("({}.into(), {})", quote(slug), selected(select));
            select.is_object().then_some(code)
        })
        .collect()
}

impl<'a> Translator<'_, 'a> {
    pub fn local_api(
        &mut self,
        object: &Term,
        name: &str,
        call: &CallExpression<'a>,
    ) -> Result<Term> {
        let options = match call.arguments.as_slice() {
            [] => Vec::new(),
            [options] => match options
                .as_expression()
                .map(Expression::get_inner_expression)
            {
                Some(Expression::ObjectExpression(options)) => self.properties(options)?,
                _ => return stop(format!("computes the options of `{name}`")),
            },
            _ => return stop(format!("calls `{name}` with several values")),
        };
        let mut values = Vec::new();
        for option in options {
            match option {
                Property::Value(key, value) => values.push((key, value)),
                _ => return stop(format!("spreads the options of `{name}`")),
            }
        }
        if object.kind == Kind::Jobs {
            return self.jobs(object, name, &values);
        }
        if name == "auth" {
            return self.authenticated(object, &values);
        }
        let has_id = values.iter().any(|(key, _)| key == "id");
        let Some(method) = known(name, has_id) else {
            return stop(format!("calls `payload.{name}`"));
        };
        let mut arguments = Vec::new();
        for wanted in method.takes {
            let value = values.iter().find(|(key, _)| key == wanted);
            let Some((_, value)) = value else {
                return stop(format!("calls `payload.{name}` without `{wanted}`"));
            };
            let term = self.value(value)?;
            arguments.push(match *wanted {
                "data" => self.document(&term)?,
                "id" => self.id(&term)?,
                _ => self.slug(&term)?,
            });
        }
        let mut code = format!("{}::new({})", method.args, arguments.join(", "));
        let has_request = values.iter().any(|(key, _)| key == "req");
        for (key, value) in &values {
            if !method.takes.contains(&key.as_str()) {
                code.push_str(&self.option(key, value, has_request)?);
            }
        }
        self.wait(
            &format!("{}.{}({code})", object.code, method.name),
            method.result,
        )
    }

    fn authenticated(
        &mut self,
        object: &Term,
        values: &[(String, &Expression<'a>)],
    ) -> Result<Term> {
        let mut request = String::from("None");
        let mut fields = Vec::new();
        for (key, value) in values {
            let term = self.value(value)?;
            match (key.as_str(), term.kind) {
                ("canSetHeaders", _) => {
                    let value = self.truthy(&term)?.into_code();
                    fields.push(format!("can_set_headers: {value}"));
                }
                ("headers", Kind::Headers) if term.code.ends_with("req.headers") => {
                    fields.push(format!("headers: {}.clone()", term.code));
                }
                ("headers", Kind::Headers) => {
                    let clone = if term.is_place { ".clone()" } else { "" };
                    fields.push(format!("headers: {}{clone}.into()", term.code));
                }
                ("req", Kind::Request) => request = format!("Some(&{})", term.code),
                _ => return stop(format!("passes `{key}` to `payload.auth`")),
            }
        }
        if fields.len() < 2 {
            fields.push("..Authenticate::default()".into());
        }
        let code = format!(
            "{}.auth({request}, Authenticate {{ {} }})",
            object.code,
            fields.join(", ")
        );
        self.wait(&code, Kind::Fields(AUTHENTICATED))
    }

    fn option(&mut self, key: &str, value: &Expression<'a>, has_request: bool) -> Result<String> {
        if key == "where" {
            return Ok(format!(".filter({})", self.condition_of_query(value)?));
        }
        if key == "file" {
            if let Ok(file) = self.value(value)
                && file.kind == Kind::Upload
            {
                return Ok(format!(".file({}.clone())", file.code));
            }
            return Ok(format!(".file({})", self.file(value)?));
        }
        let term = self.value(value)?;
        if term.kind == Kind::Undefined {
            return Ok(String::new());
        }
        let method = snake(key);
        let may_be_missing = matches!(
            term.kind,
            Kind::Item | Kind::Json | Kind::Owned | Kind::Scalar
        );
        let argument = match key {
            "locale" | "sort" if may_be_missing && !term.code.ends_with("req.locale") => {
                let value = self.reference(&term)?;
                return Ok(format!(
                    ".when_some({value}.string(), |query, own| query.{method}(own.as_str()))"
                ));
            }
            "flattenLocales" | "overrideLock" | "pagination" if may_be_missing => {
                format!("{}.defined_or(true).is_truthy()", self.reference(&term)?)
            }
            "req" => match term.kind {
                Kind::Request => format!("&{}", term.code),
                _ => return stop("computes the request"),
            },
            "allQueues"
            | "autosave"
            | "disableErrors"
            | "disableEmail"
            | "disableTransaction"
            | "disableVerificationEmail"
            | "draft"
            | "flattenLocales"
            | "overrideAccess"
            | "overrideLock"
            | "overwriteExistingFiles"
            | "pagination"
            | "publishAllLocales"
            | "sequential"
            | "showHiddenFields"
            | "trash"
            | "unpublishAllLocales" => {
                let is_default = matches!(key, "flattenLocales" | "overrideLock" | "pagination");
                let value = self.truthy(&term)?;
                if value.as_constant() == Some(is_default) {
                    return Ok(String::new());
                }
                value.into_code()
            }
            "currentDepth" | "depth" | "limit" | "page"
                if may_be_missing && !term.code.ends_with(".length()") =>
            {
                let value = self.by_reference(&term)?;
                return Ok(format!(
                    ".when_some(count_of({value}), |query, own| query.{method}(own))"
                ));
            }
            "currentDepth" | "depth" | "expiration" | "limit" | "page" => {
                self.integer(key, &term)?
            }
            "processingOrder" | "sort" => match (term.kind, &term.constant) {
                (Kind::Constant, Value::Array(items)) if items.iter().all(Value::is_string) => {
                    json_code(&term.constant)
                }
                _ => self.slug(&term)?,
            },
            "locale" if has_request && term.code.ends_with("req.locale") => {
                return Ok(String::new());
            }
            "fallbackLocale"
                if matches!(term.constant, Value::Bool(false) | Value::Null)
                    && term.kind == Kind::Constant =>
            {
                "FallbackLocale::Disabled".into()
            }
            "locale" | "fallbackLocale" => match term.constant.is_string() {
                true => self.slug(&term)?,
                false => format!("{}.as_str()", self.text(&term)?),
            },
            "user" if term.code.ends_with("req.user") => format!("{}.clone()", term.code),
            "context" if term.kind == Kind::Context => format!("{}.to_document()", term.code),
            "context" => self.document(&term)?,
            "select" if term.constant.is_object() => selected(&term.constant),
            "populate" if let Some(selects) = selects(&term.constant) => {
                format!("[{}]", selects.join(", "))
            }
            "joins" if term.constant == Value::Bool(false) => "Joins::Disabled".into(),
            "joins" => {
                self.must_throw()?;
                let value = self.by_reference(&term)?;
                return Ok(format!(
                    ".when_some(joins_of({value})?, |query, own| query.joins(own))"
                ));
            }
            "populate" | "select" => {
                let value = self.by_reference(&term)?;
                return Ok(format!(
                    ".when_some({key}_of({value}), |query, own| query.{key}(own))"
                ));
            }
            _ => return stop(format!("passes `{key}` to the Local API")),
        };
        Ok(format!(".{method}({argument})"))
    }

    fn jobs(
        &mut self,
        object: &Term,
        name: &str,
        values: &[(String, &Expression<'a>)],
    ) -> Result<Term> {
        let (method, arguments) = match name {
            "cancel" => ("cancel", "CancelJobs"),
            "handleSchedules" => ("handle_schedules", "HandleSchedules"),
            "queue" => ("queue", "QueueJob"),
            "run" | "runByID" => ("run", "RunJobs"),
            _ => return stop(format!("calls `payload.jobs.{name}`")),
        };
        let mut code = format!("{arguments}::new()");
        for (key, value) in values {
            let argument = match key.as_str() {
                "input" => {
                    let term = self.value(value)?;
                    self.document(&term)?
                }
                "queue" | "task" | "workflow" => {
                    let term = self.value(value)?;
                    self.slug(&term)?
                }
                "id" => {
                    let term = self.value(value)?;
                    self.id(&term)?
                }
                "silent" => {
                    let term = self.value(value)?;
                    format!("json!({})", self.json(&term, false)?)
                }
                "waitUntil" => match self.value(value)? {
                    term if term.kind == Kind::Text => term.code,
                    _ => return stop("computes when a job runs"),
                },
                _ => {
                    code.push_str(&self.option(key, value, false)?);
                    continue;
                }
            };
            code.push_str(&format!(".{}({argument})", snake(key)));
        }
        let term = self.wait(&format!("{}.{method}({code})", object.code), Kind::Document)?;
        Ok(match method {
            "cancel" => Term {
                kind: Kind::Undefined,
                ..term
            },
            "queue" => term,
            _ => Term::new(format!("json!({})", term.code), Kind::Owned),
        })
    }

    fn condition_of_query(&mut self, value: &Expression<'a>) -> Result<String> {
        if let Expression::ObjectExpression(object) = value.get_inner_expression()
            && let Ok(filter) = self.filter(object)
        {
            return Ok(filter);
        }
        let term = self.value(value)?;
        match term.constant.is_object() {
            true => Ok(filter(&term.constant)),
            false => Ok(format!("Where::from({})", self.document(&term)?)),
        }
    }

    pub fn slug(&mut self, term: &Term) -> Result<String> {
        match (term.kind, &term.constant) {
            (Kind::Constant, Value::String(text)) => Ok(quote(text)),
            _ => self.text(term),
        }
    }

    fn id(&mut self, term: &Term) -> Result<String> {
        match (term.kind, &term.constant) {
            (Kind::Constant, Value::String(text)) => Ok(quote(text)),
            (Kind::Constant, Value::Number(number)) if number.is_i64() => {
                Ok(format!("{number}_i64"))
            }
            (Kind::Text, _) => self.text(term),
            (Kind::Json | Kind::Owned | Kind::Item | Kind::Scalar, _) => {
                Ok(format!("{}.to_id()", self.reference(term)?))
            }
            (Kind::Integer | Kind::Number, _) => {
                let is_single = !term.code.starts_with('-') && !term.code.contains(' ');
                Ok(match is_single || term.code.starts_with('(') {
                    true => format!("{}.to_id()", term.code),
                    false => format!("({}).to_id()", term.code),
                })
            }
            _ => stop("computes an ID in an unusual way"),
        }
    }

    fn integer(&mut self, key: &str, term: &Term) -> Result<String> {
        match (term.kind, &term.constant) {
            (Kind::Constant, Value::Number(number)) if number.is_i64() => Ok(number.to_string()),
            (Kind::Integer, _) if term.code.ends_with(".len()") => {
                Ok(format!("{} as i64", term.code))
            }
            (Kind::Integer, _) => Ok(term.code.clone()),
            (Kind::Scalar, _) if term.code.ends_with(".length()") => {
                Ok(format!("{}.unwrap_or_default() as i64", term.code))
            }
            (Kind::Number | Kind::Owned, _) => Ok(format!("{} as i64", self.number(term)?)),
            _ => stop(format!("passes a `{key}` that may be missing")),
        }
    }

    pub fn document(&mut self, term: &Term) -> Result<String> {
        match (term.kind, &term.constant) {
            (Kind::Constant, Value::Object(object)) if object.is_empty() => {
                Ok("Document::new()".into())
            }
            (Kind::Constant, value @ Value::Object(_)) => {
                Ok(format!("document! {}", json_code(value)))
            }
            (Kind::Undefined, _) => Ok("Document::new()".into()),
            (Kind::Document, _) => Ok(match term.is_place {
                true => format!("{}.clone()", term.code),
                false => term.code.clone(),
            }),
            (Kind::Item | Kind::Json | Kind::Object | Kind::Optional | Kind::Owned, _) => {
                Ok(format!("{}.to_object()", self.reference(term)?))
            }
            _ => stop("computes a document in an unusual way"),
        }
    }

    pub fn first_argument<'e>(call: &'e CallExpression<'a>) -> Option<&'e Expression<'a>> {
        call.arguments.first().and_then(Argument::as_expression)
    }
}
