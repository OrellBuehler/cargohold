use std::env;

use cargohold::{AdminConfig, Config, Localization, TypescriptConfig, js::Js, sqlite};

use crate::apps::port_booking::{collections, globals::settings};

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .collection(collections::rooms())
        .collection(collections::bookings())
        .collection(collections::users())
        .collection(collections::comments())
        .collection(collections::photos())
        .db(sqlite(
            env::var("DATABASE_URL")
                .ok()
                .truthy_or("file:./app.db")
                .to_text(),
        ))
        .global(settings::settings())
        .localization(Localization::new(vec!["de".into(), "en".into()], "de").fallback(true))
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
