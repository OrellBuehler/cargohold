use std::env;

use cargohold::{AutoLogin, Config, TypescriptDeclare, languages};

const WITHOUT_DEFAULTS: &[&str] = &[
    "database/migrate-to-blocks-as-json",
    "database/migrate-to-blocks-as-json/GENERATED_after_migration.config",
];

pub fn with_defaults(app: &str, mut config: Config) -> Config {
    if WITHOUT_DEFAULTS.contains(&app) {
        return config;
    }
    let settings = &mut config.settings;
    if settings.admin.auto_login.is_unset() {
        settings.admin.auto_login = match env::var("PAYLOAD_PUBLIC_DISABLE_AUTO_LOGIN").as_deref() {
            Ok("true") => false.into(),
            _ => AutoLogin {
                email: Some("dev@payloadcms.com".into()),
                ..AutoLogin::default()
            }
            .into(),
        };
    }
    if settings.i18n.supported_languages.is_empty() {
        settings.i18n.supported_languages =
            [languages::de(), languages::en(), languages::es()].into();
    }
    if settings.typescript.declare.is_unset() {
        settings.typescript.declare = TypescriptDeclare {
            ignore_ts_error: true,
        }
        .into();
    }
    config
}
