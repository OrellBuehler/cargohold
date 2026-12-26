use cargohold::{
    Config, Localization, TypescriptConfig,
    plugins::stripe::{StripeOptions, StripeResource, StripeRest, StripeSync, stripe_plugin},
};

use crate::apps::plugin_stripe::{
    collections::{customers, products, users},
    webhooks::{
        subscription_created_or_updated::subscription_created_or_updated,
        subscription_deleted::subscription_deleted, sync_price_json::sync_price_json,
    },
};

pub fn config(config: Config) -> Config {
    config
        .collection(users::users())
        .collection(products::products())
        .collection(customers::customers())
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .plugin(stripe_plugin(
            StripeOptions::new()
                .is_test_key(true)
                .logs(true)
                .rest(StripeRest::new().allowed_methods(["customers.list"]))
                .stripe_secret_key("sk_test_123")
                .stripe_webhooks_endpoint_secret("whsec_123")
                .sync([
                    StripeSync::new("customers", StripeResource::Customers)
                        .field("name", "name")
                        .field("email", "email"),
                    StripeSync::new("products", StripeResource::Products)
                        .field("name", "name")
                        .field("price.stripePriceID", "default_price"),
                ])
                .webhook(
                    "customer.subscription.created",
                    subscription_created_or_updated,
                )
                .webhook("customer.subscription.deleted", subscription_deleted)
                .webhook(
                    "customer.subscription.updated",
                    subscription_created_or_updated,
                )
                .webhook("product.created", sync_price_json)
                .webhook("product.updated", sync_price_json),
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
