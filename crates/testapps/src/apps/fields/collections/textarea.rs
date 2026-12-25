use cargohold::{
    Collection, CollectionAdmin, DefaultValue, DefaultValueArgs, FieldAdmin, FieldHookArgs, Label,
    Value, textarea,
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

fn text_before_duplicate(args: FieldHookArgs) -> Value {
    let value = args.value.as_ref().and_then(Value::as_str);
    format!("{} - duplicate", value.unwrap_or("undefined")).into()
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
