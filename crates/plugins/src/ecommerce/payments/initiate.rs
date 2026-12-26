use cargohold_contracts::{FindById, Req, Response, Result, Select, Value, json, json_response};
use cargohold_http::read_data;
use cargohold_js::{Js, Prop};
use cargohold_local_api::LocalApi;
use http::StatusCode;

use super::{
    InitiatePaymentArgs, Payment, ProductsValidationArgs, Purchase, default_products_validation,
    message,
};
use crate::ecommerce::{id_of, items_of};

pub(super) async fn initiate(payment: Payment, req: Req) -> Result<Response> {
    let req = read_data(&req).await?;
    let purchase = match Purchase::of(req, &payment.currencies, "carts").await? {
        Ok(purchase) => purchase,
        Err(response) => return Ok(response),
    };
    let currency = purchase.currency.as_str();
    if !payment.currencies.supports(currency) {
        let text = format!("Currency {currency} is not supported.");
        return message(StatusCode::BAD_REQUEST, &text);
    }
    let items = items_of(purchase.cart.prop("items"));
    if items.is_empty() {
        let text = "Cart is required and must contain at least one item.";
        return message(StatusCode::BAD_REQUEST, text);
    }
    for item in items {
        if let Some(response) = refuse(&payment, &purchase.req, currency, item).await? {
            return Ok(response);
        }
    }
    let args = InitiatePaymentArgs {
        billing_address: purchase.req.data.prop("billingAddress").cloned(),
        cart: purchase.cart,
        currency: purchase.currency,
        customer_email: purchase.customer_email,
        customers_slug: "users".into(),
        shipping_address: purchase.req.data.prop("shippingAddress").cloned(),
        transactions_slug: payment.slugs.transactions.clone(),
        req: purchase.req,
    };
    match payment.method.initiate_payment.call(args).await {
        Ok(answer) => json_response(StatusCode::OK, &answer),
        Err(error) => {
            tracing::error!("Error initiating payment. {error}");
            message(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Error initiating payment.",
            )
        }
    }
}

async fn refuse(
    payment: &Payment,
    req: &Req,
    currency: &str,
    item: &Value,
) -> Result<Option<Response>> {
    let product = item.prop("product");
    if !product.is_truthy() || item.prop("variant").is_truthy() {
        return Ok(None);
    }
    let price_field = format!("priceIn{}", currency.to_uppercase());
    let find = FindById::new(payment.slugs.products.as_str(), id_of(product).to_id())
        .depth(0)
        .override_access(true)
        .select(Select::include(["inventory", price_field.as_str()]));
    let quantity = item.prop("quantity").to_number();
    let args = ProductsValidationArgs {
        currencies: payment.currencies.clone(),
        currency: currency.into(),
        product: req.cms.find_by_id(find).await?.unwrap_or_default(),
        quantity: if quantity.is_truthy() { quantity } else { 1.0 },
        variant: None,
    };
    let result = match &payment.products_validation {
        Some(validate) => validate.call(args).await,
        None => default_products_validation(args),
    };
    let Err(error) = result else {
        return Ok(None);
    };
    tracing::error!("Error validating product or variant during payment initiation. {error}");
    let mut body = json!({ "message": {} });
    if let Some(cause) = error.data.prop("cause") {
        body["cause"] = cause.clone();
    }
    json_response(StatusCode::BAD_REQUEST, &body).map(Some)
}
