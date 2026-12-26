use cargohold::{
    Config, I18nOptions, Localization, TypescriptConfig, document,
    plugins::redirects::{RedirectsOptions, redirects_plugin},
    text,
};

use crate::apps::plugin_redirects::collections::{pages, users};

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
        .plugin(redirects_plugin(
            RedirectsOptions::new()
                .collections(["pages"])
                .overrides(|collection| collection.field(text("customField")))
                .redirect_type_field_override(|field| field.label("Redirect Type (Overridden)"))
                .redirect_types(["301", "302"]),
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
