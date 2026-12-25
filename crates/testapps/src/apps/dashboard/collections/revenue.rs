use cargohold::{
    Collection, CollectionAdmin, DefaultValue, DefaultValueArgs, Error, Result, Value, date,
    number, select, text,
};

pub fn revenue() -> Collection {
    Collection::new("revenue")
        .admin(
            CollectionAdmin::new()
                .group("Dashboard Data")
                .use_as_title("description"),
        )
        .field(number("amount").required().min(0))
        .field(text("description").required())
        .field(
            date("date")
                .required()
                .default_value(DefaultValue::function(date_default_value)),
        )
        .field(
            select(
                "category",
                [
                    ("sales", "Sales"),
                    ("subscriptions", "Subscriptions"),
                    ("services", "Services"),
                    ("other", "Other"),
                ],
            )
            .required()
            .default_value("sales"),
        )
        .field(text("source"))
        .versions(false)
}

// Not ported yet: dashboard/collections/Revenue.ts:25
//
// () => new Date().toISOString()
fn date_default_value(_: DefaultValueArgs) -> Result<Value> {
    Err(Error::not_implemented(
        "dashboard/collections/Revenue.ts:25",
    ))
}
