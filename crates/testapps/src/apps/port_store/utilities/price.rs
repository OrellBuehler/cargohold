use std::sync::LazyLock;

use cargohold::{
    Document, Value,
    js::{Assign, Js, Prop, add, run, smallest, to_fixed},
    json,
};

fn tax_rates() -> &'static Value {
    static TAX_RATES: LazyLock<Value> = LazyLock::new(|| json!({ "CH": 8.1, "DE": 19, "AT": 20 }));
    &TAX_RATES
}

pub fn calculate_totals(
    lines: Option<&Value>,
    country: Option<&Value>,
    discount: Option<&Value>,
) -> Option<Value> {
    let country = country.given_or("CH");
    let rate = tax_rates().prop(&country.to_text()).defined_or(8.1);
    let subtotal = run(|| {
        let mut sum: Option<Value> = Some(json!(0));
        for item in lines.list().into_iter().flatten() {
            sum = run(|| {
                Some(add(
                    sum.kept_number(),
                    item.prop("quantity").to_number()
                        * item.prop("unitPrice").given_or(0).to_number(),
                ))
            });
        }
        sum
    });
    let mut reduction: Option<Value> = Some(json!(0));
    if discount.is_truthy() {
        reduction = if discount.prop("type").is("percent") {
            ((subtotal.kept_number().to_number() * discount.prop("value").to_number()) / 100.0)
                .to_json()
        } else {
            smallest([
                discount.prop("value").to_number(),
                subtotal.kept_number().to_number(),
            ])
            .to_json()
        };
    }
    let net = subtotal.kept_number().to_number() - reduction.kept_number().to_number();
    let tax = (net * rate.to_number()) / 100.0;
    Some(Value::from(
        Document::new()
            .with("subtotal", &subtotal)
            .with("reduction", &reduction)
            .with("net", net)
            .with("tax", to_fixed(tax, 2).to_number())
            .with("total", (((net + tax) * 20.0) + 0.5).floor() / 20.0),
    ))
}
