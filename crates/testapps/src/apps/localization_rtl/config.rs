use cargohold::{Config, I18nOptions, LocaleConfig, Localization, TypescriptConfig, languages};

use crate::apps::localization_rtl::collections::{posts, users};

pub fn config(config: Config) -> Config {
    config
        .collection(users::users())
        .collection(posts::posts())
        .i18n(I18nOptions {
            supported_languages: [
                languages::ar(),
                languages::de(),
                languages::en(),
                languages::es(),
            ]
            .into(),
            ..I18nOptions::default()
        })
        .localization(
            Localization::new(
                vec![
                    LocaleConfig::new("en", "English"),
                    LocaleConfig::new("ar", "Arabic").rtl(true),
                ],
                "en",
            )
            .fallback(true),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
