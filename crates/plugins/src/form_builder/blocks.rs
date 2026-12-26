use cargohold_contracts::{
    Block, ConditionArgs, DocumentExt, Field, FieldAdmin, FieldBuilder, FieldComponents, Labels,
    NumberField, SelectField, SelectOption, TextField, array, checkbox, date, number, radio,
    rich_text, row, select, text,
};

use super::t;

fn half() -> FieldAdmin {
    FieldAdmin::new().width("50%")
}

fn width() -> FieldBuilder<NumberField> {
    number("width").label(t!("fieldWidth"))
}

fn required() -> Field {
    checkbox("required").label(t!("required")).into()
}

fn required_half() -> Field {
    checkbox("required")
        .admin(half())
        .label(t!("required"))
        .into()
}

fn default_text() -> FieldBuilder<TextField> {
    text("defaultValue")
        .admin(half())
        .label(t!("defaultValue"))
        .localized()
}

fn block(slug: &str, labels: Labels) -> Block {
    Block::new(slug).labels(labels)
}

fn named(slug: &str, labels: Labels) -> Block {
    block(slug, labels).field(
        row()
            .field(text("name").admin(half()).label(t!("name")).required())
            .field(text("label").admin(half()).label(t!("label")).localized()),
    )
}

fn with_width(block: Block, other: impl Into<Field>) -> Block {
    block.field(row().field(width().admin(half())).field(other))
}

fn options(label: cargohold_contracts::Label) -> Field {
    array("options")
        .field(
            row()
                .field(
                    text("label")
                        .admin(half())
                        .label(t!("label"))
                        .localized()
                        .required(),
                )
                .field(text("value").admin(half()).label(t!("value")).required()),
        )
        .label(label)
        .labels(Labels::new(t!("optionSingular"), t!("optionPlural")))
        .into()
}

pub fn checkbox_block() -> Block {
    let labels = Labels::new(t!("checkboxSingular"), t!("checkboxPlural"));
    with_width(named("checkbox", labels), required_half())
        .field(checkbox("defaultValue").label(t!("checkedByDefault")))
}

pub fn country_block() -> Block {
    let labels = Labels::new(t!("countrySingular"), t!("countryPlural"));
    named("country", labels).field(width()).field(required())
}

pub fn date_block() -> Block {
    let labels = Labels::new(t!("dateSingular"), t!("datePlural"));
    with_width(named("date", labels), required_half())
        .field(date("defaultValue").label(t!("defaultValue")))
}

pub fn email_block() -> Block {
    let labels = Labels::new(t!("emailSingular"), t!("emailPlural"));
    named("email", labels).field(width()).field(required())
}

pub fn message_block() -> Block {
    let labels = Labels::new(t!("messageSingular"), t!("messagePlural"));
    block("message", labels).field(rich_text("message").localized())
}

pub fn number_block() -> Block {
    let labels = Labels::new(t!("numberSingular"), t!("numberPlural"));
    let default_value = number("defaultValue")
        .admin(half())
        .label(t!("defaultValue"));
    with_width(named("number", labels), default_value).field(required())
}

pub fn payment_block(processor: Option<FieldBuilder<SelectField>>) -> Block {
    let labels = Labels::new(t!("paymentFieldSingular"), t!("paymentFieldPlural"));
    let base_price = number("basePrice").admin(half()).label(t!("basePrice"));
    let mut block = with_width(named("payment", labels), base_price);
    if let Some(mut processor) = processor {
        if processor.base.label.is_none() {
            processor = processor.label(t!("paymentProcessor"));
        }
        block = block.field(processor);
    }
    block.field(price_conditions()).field(required())
}

fn component(name: &str) -> FieldAdmin {
    FieldAdmin::new().components(FieldComponents {
        field: Some(format!("@payloadcms/plugin-form-builder/client#{name}").into()),
        ..FieldComponents::default()
    })
}

fn price_conditions() -> Field {
    let has_value = |args: ConditionArgs| {
        matches!(
            args.sibling_data.text("condition"),
            Some("equals" | "notEquals")
        )
    };
    let conditions = [
        ("hasValue", t!("hasAnyValue")),
        ("equals", t!("equals")),
        ("notEquals", t!("doesNotEqual")),
    ];
    let operators = [
        ("add", t!("add")),
        ("subtract", t!("subtract")),
        ("multiply", t!("multiply")),
        ("divide", t!("divide")),
    ];
    let types = [
        ("static", t!("staticValue")),
        ("valueOfField", t!("valueOfField")),
    ];
    array("priceConditions")
        .field(text("fieldToUse").admin(component("DynamicFieldSelector")))
        .field(
            select("condition", conditions)
                .default_value("hasValue")
                .label(t!("condition")),
        )
        .field(
            text("valueForCondition")
                .admin(FieldAdmin::new().condition(has_value))
                .label(t!("value")),
        )
        .field(select("operator", operators).default_value("add"))
        .field(
            radio("valueType", types)
                .admin(FieldAdmin::new().width("100%"))
                .default_value("static")
                .label(t!("valueType")),
        )
        .field(
            text("valueForOperator")
                .admin(component("DynamicPriceSelector"))
                .label(t!("value")),
        )
        .label(t!("priceConditions"))
        .labels(Labels::new(
            t!("priceConditionsSingular"),
            t!("priceConditionsPlural"),
        ))
        .into()
}

pub fn radio_block() -> Block {
    let labels = Labels::new(t!("radioSingular"), t!("radioPlural"));
    with_width(named("radio", labels), default_text())
        .field(options(t!("radioOptions")))
        .field(required())
}

pub fn select_block() -> Block {
    let labels = Labels::new(t!("selectSingular"), t!("selectPlural"));
    with_width(named("select", labels), default_text())
        .field(row().field(text("placeholder").label(t!("placeholder"))))
        .field(options(t!("selectOptions")))
        .field(required())
}

pub fn state_block() -> Block {
    let labels = Labels::new(t!("stateSingular"), t!("statePlural"));
    named("state", labels).field(width()).field(required())
}

pub fn text_block() -> Block {
    let labels = Labels::new(t!("textSingular"), t!("textPlural"));
    with_width(named("text", labels), default_text()).field(required())
}

pub fn textarea_block() -> Block {
    let labels = Labels::new(t!("textareaSingular"), t!("textareaPlural"));
    with_width(named("textarea", labels), default_text()).field(required())
}

pub fn upload_block(collections: impl IntoIterator<Item = impl Into<SelectOption>>) -> Block {
    let labels = Labels::new(t!("uploadFieldSingular"), t!("uploadFieldPlural"));
    let max_size = number("maxFileSize")
        .admin(half().description(t!("maxFileSizeDescription")))
        .label(t!("maxFileSize"));
    let block = named("upload", labels)
        .field(
            select("uploadCollection", collections)
                .admin(FieldAdmin::new().description(t!("uploadCollectionDescription")))
                .label(t!("uploadCollection"))
                .required(),
        )
        .field(
            array("mimeTypes")
                .admin(FieldAdmin::new().description(t!("allowedFileTypesDescription")))
                .field(text("mimeType").label(t!("mimeType")).required())
                .label(t!("allowedFileTypes"))
                .labels(Labels::new(t!("mimeTypeSingular"), t!("mimeTypePlural"))),
        );
    with_width(block, max_size).field(
        row().field(required_half()).field(
            checkbox("multiple")
                .admin(half())
                .label(t!("allowMultipleFiles")),
        ),
    )
}
