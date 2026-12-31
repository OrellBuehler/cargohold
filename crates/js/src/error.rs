use std::{borrow::Borrow, error::Error as StdError, fmt};

use cargohold_contracts::{Document, Error, FieldError, Result, Validity, Value, json};
use http::StatusCode;

use crate::{Assign, Js, Prop, View, ZodError};

const PLAIN: &[&str] = &[
    "Error",
    "RangeError",
    "SyntaxError",
    "TypeError",
    "ZodError",
];

const PAYLOAD: &[&str] = &[
    "APIError",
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

pub fn field_error(path: impl Js, message: impl Js) -> FieldError {
    FieldError {
        label: None,
        locale: None,
        message: message.to_text(),
        path: path.to_text(),
        table_name: None,
    }
}

pub fn field_errors(errors: impl Js) -> Vec<FieldError> {
    let errors = errors.list().into_iter().flatten();
    errors
        .map(|error| {
            let label = error.get("label").cloned();
            FieldError {
                label: label.and_then(|label| serde_json::from_value(label).ok()),
                ..field_error(error.prop("path"), error.prop("message"))
            }
        })
        .collect()
}

#[derive(Clone, Debug)]
struct Parts(Value);

impl fmt::Display for Parts {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        Ok(())
    }
}

impl StdError for Parts {}

fn parts(error: &Error) -> Document {
    let parts = error.source.as_ref().and_then(|own| own.downcast_ref());
    match parts {
        Some(Parts(Value::Object(parts))) => parts.clone(),
        _ => Document::new(),
    }
}

fn source_value(source: &(dyn StdError + 'static)) -> Value {
    Document::new()
        .with("name", "Error")
        .with("message", source.to_string())
        .with("cause", source.source().map(source_value))
        .into()
}

fn with_part(error: &Error, name: &str, value: impl Js) -> Option<Box<dyn StdError + Send + Sync>> {
    let parts = parts(error).with("cause", error.part("cause"));
    Some(Box::new(Parts(parts.with(name, value).into())))
}

pub trait WithParts {
    fn set_part(&mut self, name: &str, value: impl Js);

    fn with_parts(self, parts: Value) -> Self;
}

impl WithParts for Error {
    fn set_part(&mut self, name: &str, value: impl Js) {
        match name {
            "message" => self.message = value.to_text(),
            "name" => self.name = value.to_text().into(),
            "status" => {
                self.status = StatusCode::from_u16(value.to_number() as u16)
                    .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
                if !PAYLOAD.contains(&&*self.name) {
                    self.is_public = self.status != StatusCode::INTERNAL_SERVER_ERROR;
                    self.source = with_part(self, "status", self.status.as_u16());
                }
            }
            _ => self.source = with_part(self, name, value),
        }
    }

    fn with_parts(mut self, parts: Value) -> Self {
        self.source = Some(Box::new(Parts(parts)));
        self
    }
}

impl WithParts for Option<Error> {
    fn set_part(&mut self, name: &str, value: impl Js) {
        if let Some(error) = self {
            error.set_part(name, value);
        }
    }

    fn with_parts(self, parts: Value) -> Self {
        self.map(|error| error.with_parts(parts))
    }
}

pub fn error_from(reason: impl Js) -> Error {
    let reason = reason.to_json();
    let mut error = Error::internal(reason.prop("message").to_text());
    for part in ["name", "status"] {
        if let Some(value) = reason.prop(part) {
            error.set_part(part, value);
        }
    }
    error.data = reason.prop("data").cloned();
    for part in ["cause", "code", "constraint", "detail", "table"] {
        if let Some(value) = reason.prop(part) {
            error.set_part(part, value);
        }
    }
    error
}

pub trait ErrorPart {
    fn error(&self) -> Option<&Error>;

    fn part(&self, name: &str) -> Option<Value>;

    fn class_name(&self) -> Option<String> {
        let error = self.error()?;
        let class = self.part("class").string();
        class.or_else(|| Some(error.name.to_string()))
    }

    fn error_cause(&self) -> Option<Value> {
        let error = self.error()?;
        let mut cause = parts(error)
            .with("name", &*error.name)
            .with("message", &error.message)
            .with("status", error.status.as_u16())
            .with("data", &error.data)
            .with("cause", error.part("cause"));
        cause.shift_remove("class");
        Some(cause.into())
    }

    fn error_json(&self) -> Option<Value> {
        let error = self.error()?;
        let name = &*error.name;
        if error.issues().is_some() {
            let own = Document::new().with("name", name);
            return Some(own.with("message", &error.message).into());
        }
        if PAYLOAD.contains(&name) && error.database_error().is_none() {
            return Some(json!({
                "data": error.data,
                "isOperational": true,
                "isPublic": error.is_public,
                "status": error.status.as_u16(),
                "name": name,
            }));
        }
        let mut own = parts(error);
        own.shift_remove("class");
        own.shift_remove("cause");
        if error.status != StatusCode::INTERNAL_SERVER_ERROR && !own.contains_key("status") {
            own.assign("status", error.status.as_u16());
        }
        if error.database_error().is_none() && !PLAIN.contains(&name) {
            own.assign("name", name);
        }
        Some(own.into())
    }

    fn error_value(&self) -> Option<Value> {
        let error = self.error()?;
        let mut own = parts(error)
            .with("name", &*error.name)
            .with("message", &error.message)
            .with("cause", error.part("cause"));
        own.shift_remove("class");
        if let Some(issues) = error.issues() {
            own.assign("issues", issues);
        }
        let is_known = PAYLOAD.contains(&&*error.name) && error.database_error().is_none();
        if is_known || error.status != StatusCode::INTERNAL_SERVER_ERROR {
            own.assign("status", error.status.as_u16());
            own.assign("data", error.data.clone().unwrap_or_default());
            own.assign("isOperational", true);
            own.assign("isPublic", error.is_public);
        }
        Some(own.into())
    }

    fn error_text(&self) -> String {
        match self.error() {
            Some(error) if error.issues().is_some() => error.message.clone(),
            Some(error) => error.to_string(),
            None => "undefined".into(),
        }
    }

    fn rethrown(&self) -> Error {
        let Some(error) = self.error() else {
            return Error::internal("undefined");
        };
        let mut own = Error::api(&error.message, error.status)
            .with_name(error.name.clone())
            .public(error.is_public);
        own.data = error.data.clone();
        own.field_errors = error.field_errors.clone();
        own.source = match error.database_error() {
            Some(cause) => Some(Box::new(cause.clone())),
            None => match parts(error) {
                parts if parts.is_empty() => None,
                parts => Some(Box::new(Parts(parts.into()))),
            },
        };
        own
    }
}

impl ErrorPart for Error {
    fn error(&self) -> Option<&Error> {
        Some(self)
    }

    fn part(&self, name: &str) -> Option<Value> {
        if let Some(cause) = self.database_error() {
            return (name == "cause").then(|| {
                Document::new()
                    .with("code", &cause.code)
                    .with("constraint", &cause.constraint)
                    .with("detail", &cause.detail)
                    .with("message", &cause.message)
                    .with("name", "error")
                    .with("table", &cause.table)
                    .into()
            });
        }
        let source = self.source.as_deref()?;
        match source.downcast_ref() {
            Some(Parts(parts)) => parts.get(name).filter(|part| !part.is_null()).cloned(),
            None if name == "cause" && !PLAIN.contains(&&*self.name) => Some(source_value(source)),
            None => None,
        }
    }
}

impl<E: Borrow<Error>> ErrorPart for Option<E> {
    fn error(&self) -> Option<&Error> {
        self.as_ref().map(Borrow::borrow)
    }

    fn part(&self, name: &str) -> Option<Value> {
        self.error()?.part(name)
    }
}

pub trait Class {
    fn is_api_error(&self, others: &[&str]) -> bool;

    fn is_made_by(&self, class: &str) -> bool;
}

impl Class for Error {
    fn is_made_by(&self, class: &str) -> bool {
        self.part("class").is(class)
    }

    fn is_api_error(&self, others: &[&str]) -> bool {
        !PLAIN.iter().chain(others).any(|own| self.is(own))
    }
}

pub fn validity(value: impl Js) -> Validity {
    match value.view() {
        View::Text(message) => Validity::from(&*message),
        _ => Validity::Valid,
    }
}

pub fn status_code(status: impl Js) -> Result<StatusCode> {
    if status.is_undefined() {
        return Ok(StatusCode::OK);
    }
    let status = status.to_number();
    let known = (200.0..600.0).contains(&status).then_some(status as u16);
    known
        .and_then(|status| StatusCode::from_u16(status).ok())
        .ok_or_else(|| Error::internal("The status of a response must be between 200 and 599"))
}
