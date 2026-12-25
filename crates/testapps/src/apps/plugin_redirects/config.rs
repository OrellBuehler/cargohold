use cargohold::{Config, I18nOptions, Localization, TypescriptConfig, document};

use crate::apps::plugin_redirects::collections::{pages, users};

// Not ported yet: plugins (redirectsPlugin), plugin-redirects/config.ts:53
pub fn config(config: Config) -> Config {
    config
        .collection(users::users())
        .collection(pages::pages())
        .i18n(I18nOptions {
            translations: [
                (
                    "de".to_string(),
                    document! {
                        "$schema": "./translation-schema.json",
                        "plugin-redirects": {
                            "customUrl": "Benutzerdefinierte URL",
                            "documentToRedirect": "Dokument zum Weiterleiten",
                            "fromUrl": "Quell-URL",
                            "internalLink": "Interner Link",
                            "redirectType": "Weiterleitungstyp",
                            "toUrlType": "Ziel-URL-Typ",
                        },
                    },
                ),
                (
                    "en".to_string(),
                    document! {
                        "$schema": "./translation-schema.json",
                        "plugin-redirects": { "fromUrl": "Source URL (Custom)" },
                    },
                ),
            ]
            .into(),
            ..I18nOptions::default()
        })
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
