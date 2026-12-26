use cargohold::{
    Document, Find, LocalApi, Result, UpdateById, Value, Where, field,
    js::{Append, Assign, Js, Prop, log, run_async},
    json,
    plugins::stripe::StripeWebhookArgs,
};

pub async fn subscription_created_or_updated(args: StripeWebhookArgs) -> Result<()> {
    let customer_stripe_id = args.event.prop("data").prop("object").prop("customer");
    log::info(format!(
        "🪝 A new subscription was created or updated in Stripe on customer \
        ID: {}, syncing to Payload...",
        customer_stripe_id.to_text()
    ));
    let source = args.event.prop("data").prop("object");
    let mut payload_product_id: Option<Value> = None;
    if let Err(error) = run_async(async {
        log::info(format!(
            "- Looking up existing Payload product with Stripe ID: {}...",
            source.prop("plan").prop("product").to_text()
        ));
        let product_query = args
            .req
            .cms
            .find(
                Find::new("products")
                    .depth(0)
                    .filter(field("stripeID").equals(source.prop("plan").prop("product").cloned()))
                    .override_access(true),
            )
            .await?;
        payload_product_id = product_query.docs.first().prop("id").cloned();
        if payload_product_id.is_truthy() {
            log::info(format!(
                "- Found existing product with Stripe ID: {}. Creating relationship...",
                source.prop("plan").prop("product").to_text()
            ));
        }
        Ok(())
    })
    .await
    {
        log::error(format!("Error finding product {}", error.message));
    }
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
                log::info("- Subscription already exists, now updating.");
                subscriptions.assign(
                    &index_of_subscription.to_string(),
                    Document::new()
                        .with("product", &payload_product_id)
                        .with("status", source.prop("status"))
                        .with("stripeProductID", source.prop("plan").prop("product")),
                );
            } else {
                log::info("- This is a new subscription, now adding.");
                subscriptions.append(
                    Document::new()
                        .with("product", &payload_product_id)
                        .with("status", source.prop("status"))
                        .with("stripeProductID", source.prop("plan").prop("product"))
                        .with("stripeSubscriptionID", source.prop("id")),
                );
            }
            if let Err(error_2) = run_async(async {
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
                log::info("✅ Successfully updated subscription.");
                Ok(())
            })
            .await
            {
                log::error(format!("- Error updating subscription: {}", error_2));
            }
        } else {
            log::info("- No existing customer found, cannot update subscription.");
        }
        Ok(())
    })
    .await;
    Ok(())
}
