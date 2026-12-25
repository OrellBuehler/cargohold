use cargohold::{Config, TypescriptConfig};

use crate::apps::plugin_ecommerce::collections::{media, users};

// Not ported yet: plugins (ecommercePlugin), plugin-ecommerce/config.ts:45
pub fn config(config: Config) -> Config {
    config
        .collection(users::users())
        .collection(media::media())
        .max_depth(10)
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
