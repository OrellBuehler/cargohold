use cargohold::{
    Collection, CollectionAdmin, DefaultValue, Value, date, now_iso, number, select, text,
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
                .default_value(DefaultValue::function(|_| Value::from(now_iso()))),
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
