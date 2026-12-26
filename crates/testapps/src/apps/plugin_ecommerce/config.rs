use std::env;

use cargohold::{
    Access, AccessArgs, Collection, Config, Document, FieldAccessArgs, TypescriptConfig, field,
    js::{Assign, Prop, When, log},
    plugins::ecommerce::{
        CartsOptions, Currencies, Currency, EcommerceAccess, EcommerceOptions, ProductsOptions,
        StripeAdapterOptions, StripeEventArgs, ecommerce_plugin, stripe_adapter,
    },
    text,
};

use crate::apps::plugin_ecommerce::collections::{media, users};

fn admin_or_published_status(args: AccessArgs) -> Access {
    if args.req.user.is_some() {
        return Access::Allow;
    }
    Access::Where(field("_status").equals("published"))
}

fn is_document_owner(args: AccessArgs) -> Access {
    if args.req.user.is_some() {
        return Access::Where(field("customer").equals(args.req.user.prop("id").cloned()));
    }
    Access::Deny
}

fn payment_intent_succeeded(args: StripeEventArgs) {
    log::info(
        Document::new()
            .with("data", args.event.prop("data").prop("object"))
            .with("event", &args.event),
    );
    log::info("Payment succeeded");
}

fn products_overrides(mut collection: Collection) -> Collection {
    collection.admin = collection
        .admin
        .default_columns(["name", "prices", "variants"])
        .use_as_title("name");
    collection.fields.insert(0, text("name").required().into());
    collection
}

pub fn config(config: Config) -> Config {
    config
        .collection(users::users())
        .collection(media::media())
        .max_depth(10)
        .plugin(ecommerce_plugin(
            EcommerceOptions::new()
                .access(
                    EcommerceAccess::new()
                        .admin_only_field_access(|args: FieldAccessArgs| args.req.user.is_some())
                        .admin_or_published_status(admin_or_published_status)
                        .customer_only_field_access(|args: FieldAccessArgs| args.req.user.is_some())
                        .is_admin(|args: AccessArgs| args.req.user.is_some())
                        .is_authenticated(|args: AccessArgs| args.req.user.is_some())
                        .is_customer(|args: FieldAccessArgs| args.req.user.is_some())
                        .is_document_owner(is_document_owner),
                )
                .carts(CartsOptions::new().allow_guest_carts(true))
                .currencies(Currencies::new(
                    "USD",
                    vec![
                        Currency::usd(),
                        Currency::eur(),
                        Currency::new("JPY", 0, "Japanese Yen", "¥"),
                    ],
                ))
                .customers_slug("users")
                .payment_methods([stripe_adapter(
                    StripeAdapterOptions::new()
                        .when_some(env::var("STRIPE_SECRET_KEY").ok(), |options, value| {
                            options.secret_key(value)
                        })
                        .webhook("payment_intent.succeeded", payment_intent_succeeded)
                        .when_some(env::var("STRIPE_WEBHOOKS_SECRET").ok(), |options, value| {
                            options.webhook_secret(value)
                        }),
                )])
                .products(
                    ProductsOptions::new()
                        .products_collection_override(products_overrides)
                        .variants(true),
                ),
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
