use cargohold_contracts::{ValidateArgs, Validity, Value};
use cargohold_fields::{
    validate_checkbox, validate_code, validate_date, validate_email, validate_number,
    validate_password, validate_point, validate_text, validate_textarea, validate_username,
};

use crate::Js;

macro_rules! validators {
    ($($name:ident: $validate:expr,)+) => {
        pub trait DefaultValidators {
            $(fn $name(&self, value: impl Js) -> Value;)+
        }

        impl DefaultValidators for ValidateArgs {
            $(
                fn $name(&self, value: impl Js) -> Value {
                    let args = Self {
                        value: value.to_json(),
                        ..self.clone()
                    };
                    match $validate(args) {
                        Validity::Valid => true.into(),
                        Validity::Invalid(message) => message.into(),
                    }
                }
            )+
        }
    };
}

validators! {
    valid_checkbox: |args| validate_checkbox(&args),
    valid_code: |args| validate_code(&args),
    valid_date: |args| validate_date(&args),
    valid_email: |args| validate_email(&args),
    valid_number: |args| validate_number(&args),
    valid_password: validate_password,
    valid_point: |args| validate_point(&args),
    valid_text: |args| validate_text(&args),
    valid_textarea: |args| validate_textarea(&args),
    valid_username: validate_username,
}
