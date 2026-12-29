use std::{borrow::Borrow, error::Error as StdError, fmt};

use cargohold_contracts::{Document, Error, FieldError, Result, Validity, Value};
use http::StatusCode;

use crate::{Assign, Js, Prop, View};

const PLAIN: &[&str] = &[
    "Error",
    "RangeError",
    "SyntaxError",
    "TypeError",
    "ZodError",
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

#[derive(Debug)]
struct Parts(Value);

impl fmt::Display for Parts {
    fn fmt(&self, _: &mut fmt::Formatter<'_>) -> fmt::Result {
        Ok(())
    }
}

impl StdError for Parts {}

pub trait WithParts {
    fn with_parts(self, parts: Value) -> Self;
}

impl WithParts for Error {
    fn with_parts(mut self, parts: Value) -> Self {
        self.source = Some(Box::new(Parts(parts)));
        self
    }
}

pub trait ErrorPart {
    fn error(&self) -> Option<&Error>;

    fn part(&self, name: &str) -> Option<Value>;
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
        let source = self.source.as_ref()?;
        let Parts(parts) = source.downcast_ref()?;
        parts.get(name).filter(|part| !part.is_null()).cloned()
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
    let status = status.to_number();
    let known = (200.0..600.0).contains(&status).then_some(status as u16);
    known
        .and_then(|status| StatusCode::from_u16(status).ok())
        .ok_or_else(|| Error::internal("The status of a response must be between 200 and 599"))
}
