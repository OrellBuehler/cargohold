use cargohold_contracts::FieldError;

use crate::Js;

pub fn field_error(path: impl Js, message: impl Js) -> FieldError {
    FieldError {
        label: None,
        locale: None,
        message: message.to_text(),
        path: path.to_text(),
        table_name: None,
    }
}
