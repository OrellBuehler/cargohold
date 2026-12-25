use cargohold::{Error, FieldError, FieldOperation, Label, Req, ValidateArgs, Validity};

pub fn validate_after_read_previous_value(args: ValidateArgs) -> Validity {
    let is_checked = args.operation == Some(FieldOperation::Validate)
        && is_on(&args.req, "requireAfterReadPreviousValue");
    if is_checked
        && args
            .previous_value
            .is_none_or(|value| value != "after-read:stored")
    {
        return "Validation must use the after-read previous value".into();
    }
    Validity::Valid
}

pub fn is_on(req: &Req, key: &str) -> bool {
    req.context.get(key).is_some_and(|value| value == true)
}

pub fn invalid(req: &Req, label: Option<Label>, errors: &[(&str, &str)]) -> Error {
    let errors = errors.iter().map(|(path, message)| FieldError {
        label: label.clone(),
        locale: None,
        message: (*message).into(),
        path: (*path).into(),
        table_name: None,
    });
    Error::validation(&req.i18n, None, None, errors.collect())
}

pub fn label<const N: usize>(names: [(&str, &str); N]) -> Label {
    let names = names.map(|(locale, name)| (locale.into(), name.into()));
    Label::Languages(names.into_iter().collect())
}
