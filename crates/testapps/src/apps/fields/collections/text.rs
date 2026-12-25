use cargohold::{
    Block, Collection, CollectionAdmin, DefaultValue, DefaultValueArgs, Error, FieldAdmin,
    FieldComponents, FieldHookArgs, FieldHookOutput, Label, Result, ValidateArgs, Validity, Value,
    array, blocks, json, row, text,
};

pub fn text_fields() -> Collection {
    Collection::new("text-fields")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .default_sort("id")
        .field(
            text("text")
                .required()
                .before_duplicate(text_before_duplicate),
        )
        .field(text("hiddenTextField").hidden())
        .field(
            text("adminHiddenTextField").admin(
                FieldAdmin::new()
                    .hidden(true)
                    .description("This field should be hidden"),
            ),
        )
        .field(
            text("disabledTextField").admin(
                FieldAdmin::new()
                    .disabled(true)
                    .description("This field should be disabled"),
            ),
        )
        .field(row().admin(FieldAdmin::new().components(FieldComponents {
            field: Some("./components/CustomField.tsx#CustomField".into()),
            ..FieldComponents::default()
        })))
        .field(text("localizedText").localized())
        .field(
            text("localizedRequiredText")
                .localized()
                .max_length(20)
                .min_length(5)
                .required()
                .default_value("default"),
        )
        .field(
            text("localizedCustomValidate")
                .localized()
                .validate(localized_custom_validate_validate),
        )
        .field(
            text("i18nText")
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
        .field(text("defaultString").default_value("default-text"))
        .field(text("defaultEmptyString").default_value(""))
        .field(
            text("defaultFunction")
                .default_value(DefaultValue::function(default_function_default_value)),
        )
        .field(
            text("defaultAsync").default_value(DefaultValue::function(default_async_default_value)),
        )
        .field(
            text("overrideLength")
                .label("Override the 40k text length default")
                .max_length(50000),
        )
        .field(
            text("fieldWithDefaultValue").default_value(DefaultValue::function(
                field_with_default_value_default_value,
            )),
        )
        .field(
            text("dependentOnFieldWithDefaultValue")
                .before_change(dependent_on_field_with_default_value_before_change),
        )
        .field(text("hasMany").has_many(true))
        .field(text("hasManySecond").has_many(true))
        .field(
            text("readOnlyHasMany")
                .has_many(true)
                .admin(FieldAdmin::new().read_only(true))
                .default_value(json!(["default"])),
        )
        .field(text("validatesHasMany").has_many(true).min_length(3))
        .field(text("localizedHasMany").has_many(true).localized())
        .field(text("withMinRows").has_many(true).min_rows(2))
        .field(text("withMaxRows").has_many(true).max_rows(4))
        .field(
            text("defaultValueFromReq")
                .default_value(DefaultValue::function(default_value_from_req_default_value)),
        )
        .field(array("array").field(text("texts").has_many(true)))
        .field(blocks("blocks").block(block_with_text()))
        .versions(false)
}

// Not ported yet: fields/collections/Text/index.ts:17
//
// ({ value }) => `${value} - duplicate`
fn text_before_duplicate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "fields/collections/Text/index.ts:17",
    ))
}

// Not ported yet: fields/collections/Text/index.ts:68
//
// (value, { previousValue, req }) => {
//   // Only rejects the sentinel, and only for `es` - proves `req.locale` is scoped to the locale being
//   // validated (not `'all'`) and that the error is attributed to the right translation.
//   if (req.locale === 'es' && value === 'reject-es') {
//     return 'rejected for the es locale'
//   }
//
//   // Proves `previousValue` is the locale's own prior value, not the whole locale-keyed object.
//   if (req.locale === 'en' && value === 'assert-previous' && previousValue !== 'prev-en') {
//     return `previousValue was ${JSON.stringify(previousValue)}`
//   }
//
//   return true
// }
fn localized_custom_validate_validate(_: ValidateArgs) -> Result<Validity> {
    Err(Error::not_implemented(
        "fields/collections/Text/index.ts:68",
    ))
}

// Not ported yet: fields/collections/Text/index.ts:114
//
// () => defaultText
fn default_function_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "fields/collections/Text/index.ts:114",
    ))
}

// Not ported yet: fields/collections/Text/index.ts:119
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
        "fields/collections/Text/index.ts:119",
    ))
}

// Not ported yet: fields/collections/Text/index.ts:136
//
// async () => {
//   const defaultValue = new Promise((resolve) => setTimeout(() => resolve('some-value'), 1))
//
//   return defaultValue
// }
fn field_with_default_value_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "fields/collections/Text/index.ts:136",
    ))
}

// Not ported yet: fields/collections/Text/index.ts:147
//
// ({ data }) => {
//   return data?.fieldWithDefaultValue || ''
// }
fn dependent_on_field_with_default_value_before_change(
    _: FieldHookArgs,
) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "fields/collections/Text/index.ts:147",
    ))
}

// Not ported yet: fields/collections/Text/index.ts:199
//
// async ({ req }) => {
//   return Promise.resolve(req.context.defaultValue)
// }
fn default_value_from_req_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "fields/collections/Text/index.ts:199",
    ))
}

fn block_with_text() -> Block {
    Block::new("blockWithText").field(text("texts").has_many(true))
}
