use cargohold::{
    Block, Collection, CollectionAdmin, DefaultValue, DefaultValueArgs, Error, FieldAdmin,
    FieldComponents, FieldHookArgs, Label, Result, UrlArgs, Value, array, blocks,
    js::{Js, Prop},
    json, row, text,
};

pub fn text_fields() -> Collection {
    Collection::new("text-fields")
        .admin(CollectionAdmin::new().use_as_title("text"))
        .default_sort("id")
        .frontend_url(|args: UrlArgs| {
            Some(format!("/text-fields/{}", args.data.prop("id").to_text()))
        })
        .field(
            text("text")
                .required()
                .before_duplicate(|args: FieldHookArgs| {
                    Some(Value::from(format!("{} - duplicate", args.value.to_text())))
                }),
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
                .default_value(DefaultValue::function(|_| Value::from("default-text"))),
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
            text("dependentOnFieldWithDefaultValue").before_change(|args: FieldHookArgs| {
                args.data.prop("fieldWithDefaultValue").truthy_or("")
            }),
        )
        .field(text("hasMany").has_many(true))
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
            text("defaultValueFromReq").default_value(DefaultValue::function(
                |args: DefaultValueArgs| args.req.context.get("defaultValue").unwrap_or_default(),
            )),
        )
        .field(array("array").field(text("texts").has_many(true)))
        .field(blocks("blocks").block(block_with_text()))
        .versions(false)
}

// Not ported yet: lexical/collections/Text/index.ts:92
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
        "lexical/collections/Text/index.ts:92",
    ))
}

// Not ported yet: lexical/collections/Text/index.ts:109
//
// async () => {
//   const defaultValue = new Promise((resolve) => setTimeout(() => resolve('some-value'), 1))
//
//   return defaultValue
// }
fn field_with_default_value_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "lexical/collections/Text/index.ts:109",
    ))
}

fn block_with_text() -> Block {
    Block::new("blockWithText").field(text("texts").has_many(true))
}
