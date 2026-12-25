use cargohold::{Config, Localization, TypescriptConfig};

use crate::apps::plugin_stripe::collections::{customers, products, users};

// Not ported yet: plugins (stripePlugin), plugin-stripe/config.ts:35
pub fn config(config: Config) -> Config {
    config
        .collection(users::users())
        .collection(products::products())
        .collection(customers::customers())
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
