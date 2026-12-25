use cargohold::{
    Collection, CollectionAdmin, DefaultValue, DefaultValueArgs, Error, FieldAdmin, FieldHookArgs,
    FieldHookOutput, Label, Result, Value, textarea,
};

pub fn textarea_fields() -> Collection {
    Collection::new("textarea-fields")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .default_sort("id")
        .field(
            textarea("text")
                .required()
                .before_duplicate(text_before_duplicate),
        )
        .field(textarea("hiddenTextField").hidden())
        .field(
            textarea("adminHiddenTextField").admin(
                FieldAdmin::new()
                    .hidden(true)
                    .description("This field should be hidden"),
            ),
        )
        .field(
            textarea("disabledTextField").admin(
                FieldAdmin::new()
                    .disabled(true)
                    .description("This field should be disabled"),
            ),
        )
        .field(textarea("localizedText").localized())
        .field(
            textarea("i18nText")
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
        .field(textarea("defaultString").default_value("default-text"))
        .field(textarea("defaultEmptyString").default_value(""))
        .field(
            textarea("defaultFunction")
                .default_value(DefaultValue::function(default_function_default_value)),
        )
        .field(
            textarea("defaultAsync")
                .default_value(DefaultValue::function(default_async_default_value)),
        )
        .field(
            textarea("overrideLength")
                .label("Override the 40k text length default")
                .max_length(50000),
        )
        .field(
            textarea("fieldWithDefaultValue").default_value(DefaultValue::function(
                field_with_default_value_default_value,
            )),
        )
        .field(
            textarea("dependentOnFieldWithDefaultValue")
                .before_change(dependent_on_field_with_default_value_before_change),
        )
        .field(
            textarea("defaultValueFromReq")
                .default_value(DefaultValue::function(default_value_from_req_default_value)),
        )
        .versions(false)
}

// Not ported yet: fields/collections/Textarea/index.ts:17
//
// ({ value }) => `${value} - duplicate`
fn text_before_duplicate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "fields/collections/Textarea/index.ts:17",
    ))
}

// Not ported yet: fields/collections/Textarea/index.ts:77
//
// () => defaultText
fn default_function_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "fields/collections/Textarea/index.ts:77",
    ))
}

// Not ported yet: fields/collections/Textarea/index.ts:82
//
// async (): Promise<string> => {
//   return new Promise((resolve) =>
//     setTimeout(() => {
//       resolve(defaultText)
//     }, 1),
//   )
// }
fn default_async_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "fields/collections/Textarea/index.ts:82",
    ))
}

// Not ported yet: fields/collections/Textarea/index.ts:99
//
// async () => {
//   const defaultValue = new Promise((resolve) => setTimeout(() => resolve('some-value'), 1))
//
//   return defaultValue
// }
fn field_with_default_value_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "fields/collections/Textarea/index.ts:99",
    ))
}

// Not ported yet: fields/collections/Textarea/index.ts:110
//
// ({ data }) => {
//   return data?.fieldWithDefaultValue || ''
// }
fn dependent_on_field_with_default_value_before_change(
    _: FieldHookArgs,
) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "fields/collections/Textarea/index.ts:110",
    ))
}

// Not ported yet: fields/collections/Textarea/index.ts:119
//
// async ({ req }) => {
//   return Promise.resolve(req.context.defaultValue)
// }
fn default_value_from_req_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "fields/collections/Textarea/index.ts:119",
    ))
}
