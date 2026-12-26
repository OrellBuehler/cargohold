use cargohold_contracts::{Error, FieldError, Result, Validity};
use http::StatusCode;

use crate::{Js, Prop, View};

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

pub trait Class {
    fn is_api_error(&self, others: &[&str]) -> bool;
}

impl Class for Error {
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
