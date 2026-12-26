use cargohold_contracts::{
    ArrayField, CheckboxField, Component, ConditionArgs, DisabledIn, Field, FieldAdmin,
    FieldBuilder, FieldComponents, GroupField, Label, Labels, NumberField, Position,
    RelationshipField, RowField, SelectField, array, checkbox, document, join, number,
    relationship, row, select, unnamed_group,
};
use cargohold_js::{Js, Prop};

use super::{Currencies, Currency, t};

pub fn amount_field(
    currencies: &Currencies,
    currency: Option<&Currency>,
) -> FieldBuilder<NumberField> {
    let mut props = document! { "currenciesConfig": currencies.to_value() };
    if let Some(currency) = currency {
        props.insert("currency".into(), serde_json::json!(currency));
    }
    let component = |path: &str| Some(Component::with_props(path, props.clone()));
    number("amount")
        .admin(FieldAdmin::new().components(FieldComponents {
            cell: component("@payloadcms/plugin-ecommerce/client#PriceCell"),
            field: component("@payloadcms/plugin-ecommerce/rsc#PriceInput"),
            ..FieldComponents::default()
        }))
        .label(t!("amount"))
}

pub fn currency_field(currencies: &Currencies) -> FieldBuilder<SelectField> {
    let supported = &currencies.supported_currencies;
    let options = supported.iter().map(|currency| {
        let code = currency.code.as_str();
        match currency.label.is_empty() {
            true => (code, code.to_owned()),
            false => (code, format!("{} ({code})", currency.label)),
        }
    });
    let field = select("currency", options)
        .admin(FieldAdmin::new().read_only(currencies.only_one()))
        .label(t!("currency"));
    match supported.first() {
        Some(first) if !currencies.default_currency.is_empty() => {
            field.default_value(first.code.as_str())
        }
        _ => field,
    }
}

pub fn status_field() -> FieldBuilder<SelectField> {
    let options = [
        ("pending", t!("pending")),
        ("processing", t!("processing")),
        ("succeeded", t!("succeeded")),
        ("failed", t!("failed")),
        ("cancelled", t!("cancelled")),
        ("expired", t!("expired")),
        ("refunded", t!("refunded")),
    ];
    select("status", options)
        .default_value("pending")
        .label(t!("status"))
        .required()
}

pub fn prices_field(
    currencies: &Currencies,
    conditional_path: Option<&str>,
) -> FieldBuilder<GroupField> {
    let description = "Prices for this product in different currencies.";
    let group = unnamed_group().admin(FieldAdmin::new().description(description));
    let supported = currencies.supported_currencies.iter();
    supported.fold(group, |group, currency| {
        group.field(price_row(currencies, currency, conditional_path))
    })
}

fn price_row(
    currencies: &Currencies,
    currency: &Currency,
    conditional_path: Option<&str>,
) -> FieldBuilder<RowField> {
    let name = currency.price_field();
    let is_enabled = format!("{name}Enabled");
    let path = match conditional_path {
        Some(path) => format!("{path}.{is_enabled}"),
        None => is_enabled.clone(),
    };
    let mut price =
        amount_field(currencies, Some(currency)).label(of_currency("priceIn", currency));
    price.base.name = Some(name);
    let admin = std::mem::take(&mut price.base.admin)
        .condition(move |args: ConditionArgs| args.sibling_data.prop(&path).is_truthy())
        .description(t!("productPriceDescription"));
    row()
        .field(enabled_field(is_enabled, currency))
        .field(price.admin(admin))
}

fn enabled_field(name: String, currency: &Currency) -> FieldBuilder<CheckboxField> {
    let style = document! { "alignSelf": "baseline", "flex": "0 0 auto" };
    checkbox(name)
        .admin(FieldAdmin::new().style(style))
        .label(of_currency("enableCurrencyPrice", currency))
}

fn of_currency(key: &'static str, currency: &Currency) -> Label {
    let vars = document! { "currency": currency.code };
    Label::new(move |i18n| i18n.t_with(&format!("plugin-ecommerce:{key}"), &vars))
}

pub fn variants_fields(variants_slug: &str, variant_types_slug: &str) -> Vec<Field> {
    let has_variants = |args: &ConditionArgs| args.data.prop("enableVariants").is_truthy();
    vec![
        checkbox("enableVariants")
            .label(t!("enableVariants"))
            .into(),
        relationship("variantTypes", variant_types_slug)
            .admin(FieldAdmin::new().condition(move |args: ConditionArgs| has_variants(&args)))
            .has_many(true)
            .label(t!("variantTypes"))
            .into(),
        join("variants", variants_slug, "product")
            .admin(
                FieldAdmin::new()
                    .condition(move |args: ConditionArgs| {
                        let types = args.data.prop("variantTypes");
                        has_variants(&args) && types.is_array() && types.length() != Some(0)
                    })
                    .default_columns(["title", "options", "inventory", "prices", "_status"])
                    .disabled(DisabledIn {
                        column: Some(true),
                        ..DisabledIn::default()
                    }),
            )
            .label(t!("availableVariants"))
            .max_depth(2)
            .into(),
    ]
}

pub(super) fn inventory_field() -> FieldBuilder<NumberField> {
    number("inventory")
        .default_value(0)
        .label(t!("inventory"))
        .min(0)
}

pub(super) fn items_field(
    products_slug: &str,
    variants_slug: Option<&str>,
) -> FieldBuilder<ArrayField> {
    let mut items = array("items")
        .admin(FieldAdmin::new().init_collapsed(true))
        .field(relationship("product", products_slug).label(t!("product")))
        .label(t!("items"))
        .labels(Labels::new(t!("item"), t!("items")));
    if let Some(variants) = variants_slug {
        items = items.field(relationship("variant", variants).label(t!("variant")));
    }
    items.field(
        number("quantity")
            .default_value(1)
            .label(t!("quantity"))
            .min(1)
            .required(),
    )
}

pub(super) fn in_sidebar() -> FieldAdmin {
    FieldAdmin::new().position(Position::Sidebar)
}

pub(super) fn customer_field(customers_slug: &str) -> FieldBuilder<RelationshipField> {
    relationship("customer", customers_slug)
        .admin(in_sidebar())
        .label(t!("customer"))
}

pub(super) fn amount_row(currencies: &Currencies) -> FieldBuilder<RowField> {
    row()
        .admin(in_sidebar())
        .field(amount_field(currencies, None))
        .field(currency_field(currencies))
}
