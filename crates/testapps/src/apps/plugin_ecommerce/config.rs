use cargohold::{
    AccessArgs, Collection, Config, FieldAccessArgs, TypescriptConfig, Where, field,
    js::log,
    plugins::ecommerce::{
        CartsOptions, Currencies, Currency, EcommerceAccess, EcommerceOptions, ProductsOptions,
        StripeAdapterOptions, StripeEventArgs, ecommerce_plugin, stripe_adapter,
    },
    text,
};

use crate::apps::plugin_ecommerce::collections::{media, users};

pub fn config(config: Config) -> Config {
    let env = |name: &str| std::env::var(name).unwrap_or_default();
    let stripe = StripeAdapterOptions::new()
        .secret_key(env("STRIPE_SECRET_KEY"))
        .webhook("payment_intent.succeeded", |args: StripeEventArgs| {
            println!("{}", args.event);
            log::info("Payment succeeded");
        })
        .webhook_secret(env("STRIPE_WEBHOOKS_SECRET"));
    let currencies = [
        Currency::usd(),
        Currency::eur(),
        Currency::new("JPY", 0, "Japanese Yen", "¥"),
    ];
    config
        .collection(users::users())
        .collection(media::media())
        .max_depth(10)
        .plugin(ecommerce_plugin(
            EcommerceOptions::new()
                .access(
                    EcommerceAccess::new()
                        .admin_only_field_access(|args: FieldAccessArgs| args.req.user.is_some())
                        .admin_or_published_status(published)
                        .customer_only_field_access(|args: FieldAccessArgs| args.req.user.is_some())
                        .is_admin(|args: AccessArgs| args.req.user.is_some())
                        .is_authenticated(|args: AccessArgs| args.req.user.is_some())
                        .is_customer(|args: FieldAccessArgs| args.req.user.is_some())
                        .is_document_owner(own),
                )
                .carts(CartsOptions::new().allow_guest_carts(true))
                .currencies(Currencies::new("USD", currencies))
                .customers_slug("users")
                .payment_methods([stripe_adapter(stripe)])
                .products(
                    ProductsOptions::new()
                        .products_collection_override(products)
                        .variants(true),
                ),
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}

fn published(args: AccessArgs) -> cargohold::Access {
    match args.req.user {
        Some(_) => true.into(),
        None => field("_status").equals("published").into(),
    }
}

fn own(args: AccessArgs) -> cargohold::Access {
    match args.req.user.as_ref().and_then(|user| user.get("id")) {
        Some(id) => Where::from(field("customer").equals(id.clone())).into(),
        None => false.into(),
    }
}

fn products(mut collection: Collection) -> Collection {
    collection.fields.insert(0, text("name").required().into());
    collection.admin.default_columns.insert(0, "name".into());
    collection.admin.use_as_title = Some("name".into());
    collection
}
