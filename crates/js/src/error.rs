use cargohold_contracts::{Error, FieldError, Result};
use http::StatusCode;

use crate::{Js, Prop};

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

pub fn status_code(status: impl Js) -> Result<StatusCode> {
    let status = status.to_number();
    let known = (200.0..600.0).contains(&status).then_some(status as u16);
    known
        .and_then(|status| StatusCode::from_u16(status).ok())
        .ok_or_else(|| Error::internal("The status of a response must be between 200 and 599"))
}
