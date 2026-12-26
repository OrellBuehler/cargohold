use cargohold::{
    Document, DocumentExt, Find, LocalApi, Result, UpdateById, Value, document, field,
    js::{Js, Prop, log},
    plugins::stripe::StripeWebhookArgs,
};

pub async fn subscription_created_or_updated(args: StripeWebhookArgs) -> Result<()> {
    let cms = &args.req.cms;
    let subscription = args.event.prop("data").prop("object");
    let customer = subscription.prop("customer").to_text();
    let product = subscription.prop("plan").prop("product").to_text();
    log::info(format!(
        "🪝 A new subscription was created or updated in Stripe on customer ID: {customer}, \
         syncing to Payload..."
    ));

    let find = Find::new("products")
        .depth(0)
        .filter(field("stripeID").equals(product.as_str()))
        .override_access(true);
    let product_id = cms.find_one(find).await?.and_then(|product| product.id());

    let find = Find::new("customers")
        .depth(0)
        .filter(field("stripeID").equals(customer.as_str()))
        .override_access(true);
    let Some(found) = cms.find_one(find).await? else {
        log::info("- No existing customer found, cannot update subscription.");
        return Ok(());
    };

    let id = subscription.prop("id").to_text();
    let mut subscriptions = subscriptions_of(&found);
    let mut own = document! {
        "product": product_id,
        "status": subscription.prop("status"),
        "stripeProductID": product,
    };
    let known = subscriptions
        .iter_mut()
        .find(|one| one.prop("stripeSubscriptionID").is(&*id));
    match known {
        Some(known) => *known = own.into(),
        None => {
            own.insert("stripeSubscriptionID".into(), id.into());
            subscriptions.push(own.into());
        }
    }
    save(&args, &found, subscriptions).await
}

pub(super) fn subscriptions_of(customer: &Document) -> Vec<Value> {
    let subscriptions = customer.get("subscriptions");
    let subscriptions = subscriptions.and_then(Value::as_array);
    subscriptions.cloned().unwrap_or_default()
}

pub(super) async fn save(
    args: &StripeWebhookArgs,
    customer: &Document,
    subscriptions: Vec<Value>,
) -> Result<()> {
    let Some(id) = customer.id() else {
        return Ok(());
    };
    let data = document! { "skipSync": true, "subscriptions": subscriptions };
    let update = UpdateById::new("customers", id, data).override_access(true);
    args.req.cms.update_by_id(update).await?;
    log::info("✅ Successfully updated subscription.");
    Ok(())
}
