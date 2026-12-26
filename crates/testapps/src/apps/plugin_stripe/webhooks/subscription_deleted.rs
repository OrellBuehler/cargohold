use cargohold::{
    Document, Find, LocalApi, Result, UpdateById, Value, Where,
    js::{Assign, Js, Prop, log, run_async},
    json,
    plugins::stripe::StripeWebhookArgs,
};

pub async fn subscription_deleted(args: StripeWebhookArgs) -> Result<()> {
    let customer_stripe_id = args.event.prop("data").prop("object").prop("customer");
    log::info(format!(
        "🪝 A new subscription was deleted in Stripe on customer ID: {}, \
        deleting from Payload...",
        customer_stripe_id.to_text()
    ));
    let source = args.event.prop("data").prop("object");
    let _ = run_async(async {
        log::info(format!(
            "- Looking up existing Payload customer with Stripe ID: {}.",
            customer_stripe_id.to_text()
        ));
        let customer_req = args
            .req
            .cms
            .find(
                Find::new("customers")
                    .depth(0)
                    .filter(Where::from(
                        Document::new().with("stripeID", customer_stripe_id),
                    ))
                    .override_access(true),
            )
            .await?;
        let found_customer = customer_req.docs.first();
        if found_customer.is_some() {
            log::info("- Found existing customer, now updating.");
            let mut subscriptions: Option<Value> =
                found_customer.prop("subscriptions").truthy_or(json!([]));
            let index_of_subscription = subscriptions
                .list()
                .and_then(|items| {
                    items
                        .iter()
                        .position(|item| item.prop("stripeSubscriptionID").is(source.prop("id")))
                })
                .map_or(-1, |at| at as i64);
            if index_of_subscription > -1 {
                subscriptions.assign_at(&[&index_of_subscription.to_string()], None::<Value>);
            }
            if let Err(error) = run_async(async {
                args.req
                    .cms
                    .update_by_id(
                        UpdateById::new(
                            "customers",
                            found_customer.prop("id").to_id(),
                            Document::new()
                                .with("skipSync", true)
                                .with("subscriptions", &subscriptions),
                        )
                        .override_access(true),
                    )
                    .await?;
                log::info("✅ Successfully deleted subscription.");
                Ok(())
            })
            .await
            {
                log::error(format!("- Error deleting subscription: {}", error));
            }
        } else {
            log::info("- No existing customer found, cannot update subscription.");
        }
        Ok(())
    })
    .await;
    Ok(())
}
