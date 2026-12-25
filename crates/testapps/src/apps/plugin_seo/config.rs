use cargohold::{Config, I18nOptions, Localization, TypescriptConfig, document, languages};

use crate::apps::plugin_seo::{
    collections::{media, pages, pages_with_imported_fields, users},
    globals::site_settings,
};

// Not ported yet: plugins (seoPlugin), plugin-seo/config.ts:80
pub fn config(config: Config) -> Config {
    config
        .collection(users::users())
        .collection(pages::pages())
        .collection(media::media())
        .collection(pages_with_imported_fields::pages_with_imported_fields())
        .global(site_settings::site_settings())
        .i18n(I18nOptions {
            supported_languages: [languages::en(), languages::es()].into(),
            translations: [(
                "es".to_string(),
                document! { "plugin-seo": { "autoGenerate": "Auto-génerar" } },
            )]
            .into(),
            ..I18nOptions::default()
        })
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
