use cargohold::{
    Block, Collection, CollectionAdmin, DefaultValue, DefaultValueArgs, FieldAdmin,
    FieldComponents, FieldHookArgs, Label, Locale, ValidateArgs, Validity, Value, array, blocks,
    json, row, text,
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

fn text_before_duplicate(args: FieldHookArgs) -> Value {
    let value = args.value.as_ref().and_then(Value::as_str);
    format!("{} - duplicate", value.unwrap_or("undefined")).into()
}

fn localized_custom_validate_validate(args: ValidateArgs) -> Validity {
    let locale = args.req.locale.as_ref().map(Locale::as_str);
    let value = args.value.as_ref().and_then(Value::as_str);
    let previous = args.previous_value;
    match (locale, value) {
        (Some("es"), Some("reject-es")) => "rejected for the es locale".into(),
        (Some("en"), Some("assert-previous"))
            if previous
                .as_ref()
                .is_none_or(|previous| previous != "prev-en") =>
        {
            let previous = previous.map_or("undefined".into(), |previous| previous.to_string());
            format!("previousValue was {previous}").into()
        }
        _ => Validity::Valid,
    }
}

fn default_function_default_value(_: DefaultValueArgs) -> &'static str {
    "default-text"
}

fn default_async_default_value(_: DefaultValueArgs) -> &'static str {
    "default-text"
}

fn field_with_default_value_default_value(_: DefaultValueArgs) -> &'static str {
    "some-value"
}

fn dependent_on_field_with_default_value_before_change(args: FieldHookArgs) -> Value {
    let data = args.data.as_deref();
    let value = data.and_then(|data| data.get("fieldWithDefaultValue"));
    value
        .filter(|value| !value.is_null())
        .cloned()
        .unwrap_or_else(|| "".into())
}

fn default_value_from_req_default_value(args: DefaultValueArgs) -> Value {
    args.req.context.get("defaultValue").unwrap_or_default()
}

fn block_with_text() -> Block {
    Block::new("blockWithText").field(text("texts").has_many(true))
}
