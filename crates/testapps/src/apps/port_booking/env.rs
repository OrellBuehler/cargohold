use std::sync::LazyLock;

use cargohold::{
    Value,
    js::{Js, Schema, environment, zod},
};

fn schema() -> &'static Schema {
    static SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
        zod::object([
            (
                "DATABASE_URL",
                zod::string().min(1).default("file:./app.db"),
            ),
            ("MAX_GUESTS", zod::number().coerced().int().gt(0).default(4)),
            (
                "PAYLOAD_SECRET",
                zod::string().min(8).default("secret-of-the-booking-app"),
            ),
            ("SUPPORT_EMAIL", zod::string().email().optional()),
            (
                "TOPICS",
                zod::string()
                    .default("rooms, prices")
                    .transform(|value: Option<&Value>| {
                        value.split(",").list().map(|items| {
                            items
                                .iter()
                                .map(|topic| topic.trimmed().to_json())
                                .collect::<Value>()
                        })
                    }),
            ),
        ])
    });
    &SCHEMA
}

pub fn env() -> &'static Value {
    static ENV: LazyLock<Value> = LazyLock::new(|| schema().parse_or_exit(environment()));
    &ENV
}
