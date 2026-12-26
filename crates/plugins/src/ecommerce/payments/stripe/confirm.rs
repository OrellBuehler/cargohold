use std::sync::Arc;

use cargohold_contracts::{Document, Error, Find, Result, Value, document, field, json};
use cargohold_js::{Js, Prop};
use cargohold_local_api::LocalApi;

use super::{API_VERSION, StripeAdapterOptions, settlement::Settlement};
use crate::ecommerce::{normalize_email, payments::ConfirmOrderArgs};

pub(super) async fn confirm(
    options: Arc<StripeAdapterOptions>,
    args: ConfirmOrderArgs,
) -> Result<Value> {
    if options.secret_key.is_empty() {
        return Err(failed("Stripe secret key is required"));
    }
    let intent_id = args.data.prop("paymentIntentID").string();
    let intent_id = intent_id.filter(|id| !id.is_empty());
    let intent_id = intent_id.ok_or_else(|| failed("PaymentIntent ID is required"))?;
    settle(&options, &args, &intent_id)
        .await
        .inspect_err(|error| {
            tracing::error!("Error confirming order with Stripe {error}");
        })
}

async fn settle(
    options: &StripeAdapterOptions,
    args: &ConfirmOrderArgs,
    intent_id: &str,
) -> Result<Value> {
    let req = &args.req;
    let transaction = find_transaction(args, intent_id).await?;
    let transaction_id = required_id("transaction ID", transaction.prop("id"))?;
    let stripe = options.stripe(API_VERSION);
    let intent = stripe.call("paymentIntents.retrieve", [intent_id.into()]);
    let intent = intent.await?;
    let metadata = intent.prop("metadata");
    let items = parsed("cartItemsSnapshot", metadata.prop("cartItemsSnapshot"))?;
    let address = match metadata.prop("shippingAddress") {
        None => None,
        address => match parsed("shippingAddress", address)? {
            address if address.is_object() => Some(address),
            _ => return Err(failed("shippingAddress metadata is invalid")),
        },
    };
    let email = args.data.prop("customerEmail");
    let purchaser = match &req.user {
        None => document! { "customerEmail": normalize_email(email) },
        Some(user) => {
            let id = required_id("authenticated customer ID", user.prop("id"))?;
            document! { "customer": id }
        }
    };
    Settlement {
        cart_id: args.data.prop("cartID"),
        cart_items: &items,
        customer_email: email,
        intent: &intent,
        intent_id,
        transaction: &transaction,
        user: req.user.as_ref(),
    }
    .check()?;
    let mut order = document! {
        "amount": transaction.prop("amount"),
        "currency": transaction.prop("currency"),
    };
    order.extend(purchaser);
    order.insert("items".into(), items);
    if let Some(address) = address {
        order.insert("shippingAddress".into(), address);
    }
    order.insert("status".into(), "processing".into());
    let order = args.finalize_order.call(order, transaction_id).await?;
    let mut answer = json!({
        "message": "Payment initiated successfully",
        "orderID": required_id("order ID", order.prop("id"))?,
        "transactionID": transaction_id,
    });
    if let Some(token @ Value::String(_)) = order.prop("accessToken") {
        answer["accessToken"] = token.clone();
    }
    Ok(answer)
}

async fn find_transaction(args: &ConfirmOrderArgs, intent_id: &str) -> Result<Document> {
    let find = Find::new(args.transactions_slug.as_str())
        .depth(0)
        .disable_errors(true)
        .filter(field("stripe.paymentIntentID").equals(intent_id))
        .override_access(true)
        .req(&args.req);
    let found = args.req.cms.find_unique(find).await?;
    found
        .ok_or_else(|| failed("Expected exactly one transaction for the provided PaymentIntent ID"))
}

fn parsed(name: &str, value: Option<&Value>) -> Result<Value> {
    let text = value.and_then(Value::as_str).unwrap_or_default();
    serde_json::from_str(text)
        .map_err(|_| failed(&format!("{name} metadata is missing or invalid")))
}

fn required_id<'a>(name: &str, id: Option<&'a Value>) -> Result<&'a Value> {
    let is_id = |id: &&Value| match id {
        Value::Number(_) => true,
        Value::String(id) => !str::trim(id).is_empty(),
        _ => false,
    };
    id.filter(is_id)
        .ok_or_else(|| failed(&format!("{name} is missing or invalid")))
}

fn failed(message: &str) -> Error {
    Error::internal(message)
}
