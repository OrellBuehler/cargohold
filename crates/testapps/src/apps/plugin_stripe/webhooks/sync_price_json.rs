use cargohold::{
    DocumentExt, Find, LocalApi, Result, UpdateById, document, field,
    js::{Js, Prop, log, stringify},
    plugins::stripe::StripeWebhookArgs,
};

pub async fn sync_price_json(args: StripeWebhookArgs) -> Result<()> {
    let cms = &args.req.cms;
    let product = args.event.prop("data").prop("object");
    let stripe_id = product.prop("id").to_text();
    log::info(format!(
        "🪝 A price was created or updated in Stripe on product ID: {stripe_id}, \
         syncing price JSON to Payload..."
    ));

    let find = Find::new("products")
        .filter(field("stripeID").equals(stripe_id.as_str()))
        .override_access(true);
    let Some(id) = cms.find_one(find).await?.and_then(|product| product.id()) else {
        return Ok(());
    };

    let price = product.prop("default_price").to_text();
    let price = args.stripe.call("prices.retrieve", [price.into()]).await?;
    let data = document! {
        "price": { "stripeJSON": stringify(price) },
        "skipSync": true,
    };
    let update = UpdateById::new("products", id, data).override_access(true);
    cms.update_by_id(update).await?;
    log::info("✅ Successfully updated product price.");
    Ok(())
}
