use cargohold::{Config, Localization, TypescriptConfig};

use crate::apps::plugin_nested_docs::collections::{categories, pages, users};

// Not ported yet: plugins (nestedDocsPlugin), plugin-nested-docs/config.ts:29
// Not ported yet: plugins (nestedDocsPlugin), plugin-nested-docs/config.ts:34
pub fn config(config: Config) -> Config {
    config
        .collection(pages::pages())
        .collection(categories::categories())
        .collection(users::users())
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
