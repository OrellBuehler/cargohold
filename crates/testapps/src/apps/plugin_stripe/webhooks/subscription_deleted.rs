use cargohold::{
    Find, LocalApi, Result, field,
    js::{Js, Prop, log},
    plugins::stripe::StripeWebhookArgs,
};

use super::subscription_created_or_updated::{save, subscriptions_of};

pub async fn subscription_deleted(args: StripeWebhookArgs) -> Result<()> {
    let subscription = args.event.prop("data").prop("object");
    let customer = subscription.prop("customer").to_text();
    log::info(format!(
        "🪝 A new subscription was deleted in Stripe on customer ID: {customer}, \
         deleting from Payload..."
    ));

    let find = Find::new("customers")
        .depth(0)
        .filter(field("stripeID").equals(customer.as_str()))
        .override_access(true);
    let Some(found) = args.req.cms.find_one(find).await? else {
        log::info("- No existing customer found, cannot update subscription.");
        return Ok(());
    };

    let id = subscription.prop("id").to_text();
    let mut subscriptions = subscriptions_of(&found);
    subscriptions.retain(|one| !one.prop("stripeSubscriptionID").is(&*id));
    save(&args, &found, subscriptions).await
}
