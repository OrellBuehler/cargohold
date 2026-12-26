use std::sync::Arc;

use cargohold_contracts::{Create, Document, Error, Result, Value, document, json};
use cargohold_js::{Js, Prop, stringify, without};
use cargohold_local_api::LocalApi;

use super::{INITIATE_API_VERSION, StripeAdapterOptions};
use crate::ecommerce::{id_of, items_of, payments::InitiatePaymentArgs};

pub(super) async fn initiate(
    options: Arc<StripeAdapterOptions>,
    args: InitiatePaymentArgs,
) -> Result<Value> {
    let failed = |message: &str| Err(Error::internal(message));
    let items = items_of(args.cart.prop("items"));
    let amount = args.cart.prop("subtotal");
    if options.secret_key.is_empty() {
        return failed("Stripe secret key is required.");
    }
    if args.currency.is_empty() {
        return failed("Currency is required.");
    }
    if items.is_empty() {
        return failed("Cart is empty or not provided.");
    }
    if args.customer_email.is_empty() {
        return failed("A valid customer email is required to make a purchase.");
    }
    let Some(amount) = amount.filter(|amount| amount.is_number() && amount.is_above(0)) else {
        return failed("A valid amount is required to initiate a payment.");
    };
    let items = items.iter().map(flat).collect();
    pay(&options, &args, items, amount)
        .await
        .inspect_err(|error| {
            tracing::error!("Error initiating payment with Stripe {error}");
        })
}

fn flat(item: &Value) -> Value {
    let mut flat = without(item, &["product", "variant"]);
    flat.insert("product".into(), json!(id_of(item.prop("product"))));
    flat.insert("quantity".into(), json!(item.prop("quantity")));
    if let Some(variant) = id_of(item.prop("variant")).filter(|id| id.is_truthy()) {
        flat.insert("variant".into(), variant.clone());
    }
    flat.into()
}

async fn pay(
    options: &StripeAdapterOptions,
    args: &InitiatePaymentArgs,
    items: Vec<Value>,
    amount: &Value,
) -> Result<Value> {
    let stripe = options.stripe(INITIATE_API_VERSION);
    let req = &args.req;
    let email = json!({ "email": args.customer_email });
    let customers = stripe.call("customers.list", [email.clone()]).await?;
    let customer = customers.prop("data").prop(0).prop("id");
    let customer_id = match customer.filter(|id| id.is_truthy()) {
        Some(id) => id.clone(),
        None => {
            let customer = stripe.call("customers.create", [email]).await?;
            customer.prop("id").cloned().unwrap_or_default()
        }
    };
    let cart_id = args.cart.prop("id");
    let mut metadata = document! {
        "cartID": cart_id,
        "cartItemsSnapshot": stringify(&items),
    };
    if let Some(address) = &args.shipping_address {
        metadata.insert("shippingAddress".into(), stringify(address).into());
    }
    let intent = json!({
        "amount": amount,
        "automatic_payment_methods": { "enabled": true },
        "currency": args.currency,
        "customer": customer_id,
        "metadata": metadata,
    });
    let intent = stripe.call("paymentIntents.create", [intent]).await?;
    let mut transaction: Document = match &req.user {
        Some(user) => document! { "customer": user.prop("id") },
        None => document! { "customerEmail": args.customer_email },
    };
    transaction.extend(document! {
        "amount": intent.prop("amount"),
        "billingAddress": args.billing_address,
        "cart": cart_id,
        "currency": intent.prop("currency").upper_case(),
        "items": items,
        "paymentMethod": "stripe",
        "status": "pending",
        "stripe": { "customerID": customer_id, "paymentIntentID": intent.prop("id") },
    });
    if args.billing_address.is_none() {
        transaction.shift_remove("billingAddress");
    }
    let create = Create::new(args.transactions_slug.as_str(), transaction)
        .override_access(true)
        .req(req);
    req.cms.create(create).await?;
    Ok(json!({
        "clientSecret": intent.prop("client_secret").truthy_or(""),
        "message": "Payment initiated successfully",
        "paymentIntentID": intent.prop("id"),
    }))
}
