use cargohold::{
    Document, Find, LocalApi, Result, UpdateById, Value, field,
    js::{Assign, Js, Prop, log, run_async, stringify},
    plugins::stripe::StripeWebhookArgs,
};

pub async fn sync_price_json(args: StripeWebhookArgs) -> Result<()> {
    let customer_stripe_id = args.event.prop("data").prop("object").prop("customer");
    log::info(format!(
        "🪝 A price was created or updated in Stripe on customer ID: {}, \
        syncing price JSON to Payload...",
        customer_stripe_id.to_text()
    ));
    let source = args.event.prop("data").prop("object");
    let mut payload_product_id: Option<Value> = None;
    if let Err(error) = run_async(async {
        log::info(format!(
            "- Looking up existing Payload product with Stripe ID: {}...",
            source.prop("id").to_text()
        ));
        let product_query = args
            .req
            .cms
            .find(
                Find::new("products")
                    .filter(field("stripeID").equals(source.prop("id").cloned()))
                    .override_access(true),
            )
            .await?;
        payload_product_id = product_query.docs.first().prop("id").cloned();
        if payload_product_id.is_truthy() {
            log::info(format!(
                "- Found existing product with Stripe ID: {}, saving price JSON...",
                source.prop("id").to_text()
            ));
        }
        Ok(())
    })
    .await
    {
        log::error(format!("Error finding product {}", error.message));
    }
    if let Err(error_2) = run_async(async {
        let stripe_price = args
            .stripe
            .call(
                "prices.retrieve",
                [source.prop("default_price").cloned().unwrap_or_default()],
            )
            .await?;
        args.req
            .cms
            .update_by_id(
                UpdateById::new(
                    "products",
                    payload_product_id.to_id(),
                    Document::new()
                        .with(
                            "price",
                            Document::new().with("stripeJSON", stringify(&stripe_price)),
                        )
                        .with("skipSync", true),
                )
                .override_access(true),
            )
            .await?;
        log::info("✅ Successfully updated product price.");
        Ok(())
    })
    .await
    {
        log::error(format!("- Error updating product price: {}", error_2));
    }
    Ok(())
}
