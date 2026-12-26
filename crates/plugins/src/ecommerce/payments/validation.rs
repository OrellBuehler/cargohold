use cargohold_contracts::{Document, Error, Function, Result, json};
use cargohold_js::{Js, Prop};

use crate::ecommerce::Currencies;

pub type ProductsValidation = Function<ProductsValidationArgs, ()>;

#[derive(Clone, Debug)]
pub struct ProductsValidationArgs {
    pub currencies: Currencies,
    pub currency: String,
    pub product: Document,
    pub quantity: f64,
    pub variant: Option<Document>,
}

fn has_too_few(item: &Document, quantity: f64) -> bool {
    let inventory = item.prop("inventory");
    inventory.is(0) || (inventory.is_truthy() && inventory.is_below(quantity))
}

pub fn default_products_validation(args: ProductsValidationArgs) -> Result<()> {
    let ProductsValidationArgs {
        currency,
        product,
        quantity,
        variant,
        ..
    } = args;
    if currency.is_empty() {
        return Err(Error::internal(
            "Currency must be provided for product validation.",
        ));
    }
    let price_field = format!("priceIn{}", currency.to_uppercase());
    if let Some(variant) = variant {
        let id = variant.prop("id").to_text();
        if !variant.prop(&price_field).is_truthy() {
            return Err(Error::internal(format!(
                "Variant with ID {id} does not have a price in {currency}."
            )));
        }
        if has_too_few(&variant, quantity) {
            return Err(Error::internal(format!(
                "Variant with ID {id} is out of stock or does not have enough inventory."
            )));
        }
        return Ok(());
    }
    let id = product.prop("id");
    if !product.prop(&price_field).is_truthy() {
        let cause = json!({ "code": "MissingPrice", "codes": [id, currency] });
        return Err(Error::internal("Product does not have a price in.")
            .with_data(json!({ "cause": cause })));
    }
    if has_too_few(&product, quantity) {
        let cause = json!({ "code": "OutOfStock", "codes": [id] });
        let message = "Product is out of stock or does not have enough inventory.";
        return Err(Error::internal(message).with_data(json!({ "cause": cause })));
    }
    Ok(())
}
