use std::env;

use cargohold::{AdminConfig, Config, Localization, TypescriptConfig};

use crate::apps::port_booking::src::{collections, globals::settings};

// Not ported yet: db (sqliteAdapter), src/payload.config.ts:37
pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().user("users"))
        .collection(collections::rooms())
        .collection(collections::bookings())
        .collection(collections::users())
        .collection(collections::comments())
        .global(settings::settings())
        .localization(Localization::new(vec!["de".into(), "en".into()], "de").fallback(true))
        .secret(env::var("PAYLOAD_SECRET").unwrap_or_default())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
