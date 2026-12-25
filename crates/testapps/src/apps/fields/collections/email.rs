use cargohold::{
    Collection, DefaultValue, DefaultValueArgs, DisabledIn, Error, FieldAdmin, FieldComponents,
    Label, Result, Value, email,
};

pub fn email_fields() -> Collection {
    Collection::new("email-fields")
        .default_sort("id")
        .field(email("email").required())
        .field(email("localizedEmail").localized())
        .field(email("emailWithAutocomplete").admin(FieldAdmin::new().auto_complete("username")))
        .field(
            email("i18nEmail")
                .admin(
                    FieldAdmin::new()
                        .description(Label::languages([
                            ("en", "en description"),
                            ("es", "es description"),
                        ]))
                        .placeholder(Label::languages([
                            ("en", "en placeholder"),
                            ("es", "es placeholder"),
                        ])),
                )
                .label(Label::languages([("en", "Text en"), ("es", "Text es")])),
        )
        .field(email("defaultEmail").default_value("dev@example.com"))
        .field(email("defaultEmptyString").default_value(""))
        .field(
            email("defaultFunction")
                .default_value(DefaultValue::function(default_function_default_value)),
        )
        .field(
            email("defaultAsync")
                .default_value(DefaultValue::function(default_async_default_value)),
        )
        .field(
            email("customLabel").admin(FieldAdmin::new().components(FieldComponents {
                label: Some("/collections/Email/CustomLabel.js#CustomLabel".into()),
                ..FieldComponents::default()
            })),
        )
        .field(
            email("customError").admin(FieldAdmin::new().components(FieldComponents {
                error: Some("/collections/Email/CustomError.js#CustomError".into()),
                ..FieldComponents::default()
            })),
        )
        .field(
            email("beforeAndAfterInput").admin(FieldAdmin::new().components(FieldComponents {
                after_input: vec!["/collections/Email/AfterInput.js#AfterInput".into()],
                before_input: vec!["/collections/Email/BeforeInput.js#BeforeInput".into()],
                ..FieldComponents::default()
            })),
        )
        .field(
            email("disableListColumnText").admin(FieldAdmin::new().disabled(DisabledIn {
                column: Some(true),
                ..DisabledIn::default()
            })),
        )
        .field(
            email("disableListFilterText").admin(FieldAdmin::new().disabled(DisabledIn {
                filter: Some(true),
                ..DisabledIn::default()
            })),
        )
        .versions(false)
}

// Not ported yet: fields/collections/Email/index.ts:57
//
// () => defaultEmail
fn default_function_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "fields/collections/Email/index.ts:57",
    ))
}

// Not ported yet: fields/collections/Email/index.ts:62
//
// async (): Promise<string> => {
//   return new Promise((resolve) =>
//     setTimeout(() => {
//       resolve(defaultEmail)
//     }, 1),
//   )
// }
fn default_async_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "fields/collections/Email/index.ts:62",
    ))
}
