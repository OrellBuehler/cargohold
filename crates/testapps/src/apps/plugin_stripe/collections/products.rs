use cargohold::{Collection, CollectionAdmin, FieldAdmin, group, text, textarea};

pub fn products() -> Collection {
    Collection::new("products")
        .admin(CollectionAdmin::new().default_columns(["name"]))
        .field(text("name").label("Name"))
        .field(
            group("price")
                .admin(
                    FieldAdmin::new()
                        .description("All pricing information is managed in Stripe and will be reflected here.")
                        .read_only(true),
                )
                .field(text("stripePriceID").label("Stripe Price ID"))
                .field(textarea("stripeJSON").label("Stripe JSON"))
                .label("Price"),
        )
        .timestamps(true)
        .versions(false)
}
