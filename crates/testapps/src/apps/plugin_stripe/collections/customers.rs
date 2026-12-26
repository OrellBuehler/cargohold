use std::env;

use cargohold::{
    Auth, Collection, CollectionAdmin, FieldAdmin, FieldComponents, Value, array, document, js::Js,
    relationship, select, text, ui,
};

pub fn customers() -> Collection {
    Collection::new("customers")
        .admin(
            CollectionAdmin::new()
                .default_columns(["email", "name"])
                .use_as_title("email"),
        )
        .auth(Auth::new().use_api_key(true))
        .field(text("name").label("Name"))
        .field(
            array("subscriptions")
                .admin(FieldAdmin::new().description(
                    "All subscriptions are managed in Stripe and will be reflected \
        here. Use the link in the sidebar to go directly to this customer \
        in Stripe to begin managing their subscriptions.",
                ))
                .field(
                    ui("link")
                        .admin(
                            FieldAdmin::new()
                                .components(FieldComponents {
                                    field: Some(
                                        "@payloadcms/plugin-stripe/client#LinkToDoc".into(),
                                    ),
                                    ..FieldComponents::default()
                                })
                                .custom(document! {
                                    "isTestKey": Value::from(
                                        env::var("PAYLOAD_PUBLIC_IS_STRIPE_TEST_KEY")
                                            .ok()
                                            .is("true"),
                                    ),
                                    "nameOfIDField": "stripeSubscriptionID",
                                    "stripeResourceType": "subscriptions",
                                }),
                        )
                        .label("Link"),
                )
                .field(
                    text("stripeSubscriptionID")
                        .admin(FieldAdmin::new().read_only(true))
                        .label("Stripe ID"),
                )
                .field(
                    text("stripeProductID")
                        .admin(FieldAdmin::new().read_only(true))
                        .label("Product ID"),
                )
                .field(relationship("product", "products").admin(FieldAdmin::new().read_only(true)))
                .field(
                    select(
                        "status",
                        [
                            ("active", "Active"),
                            ("canceled", "Canceled"),
                            ("incomplete", "Incomplete"),
                            ("incomplete_expired", "Incomplete Expired"),
                            ("past_due", "Past Due"),
                            ("trialing", "Trialing"),
                            ("unpaid", "Unpaid"),
                        ],
                    )
                    .admin(FieldAdmin::new().read_only(true))
                    .label("Status"),
                )
                .label("Subscriptions"),
        )
        .timestamps(true)
        .versions(false)
}
