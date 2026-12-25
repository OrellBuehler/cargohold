use cargohold::{
    AdminConfig, AdminTimezones, Config, Localization, TimezoneOption, TypescriptConfig,
    default_timezones, document,
};

use crate::apps::fields::{base_config, config_blockreferences};

pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .components(document! {
                    "afterNavLinks": ["/components/AfterNavLinks.js#AfterNavLinks"],
                    "views": {
                        "StandaloneInputs": {
                            "Component": "/components/StandaloneInputs/index.js#StandaloneInputs",
                            "path": "/standalone-inputs",
                        },
                    },
                })
                .custom(document! { "client": { "new-value": "client available" } })
                .timezones(AdminTimezones {
                    default_timezone: Some("America/Monterrey".into()),
                    supported_timezones: default_timezones()
                        .into_iter()
                        .chain([
                            TimezoneOption {
                                label: "(GMT-6) Monterrey, Nuevo Leon".into(),
                                value: "America/Monterrey".into(),
                            },
                            TimezoneOption {
                                label: "Custom UTC".into(),
                                value: "UTC".into(),
                            },
                        ])
                        .collect(),
                }),
        )
        .block(config_blockreferences::config_block_test())
        .block(config_blockreferences::conditional_reference())
        .block(config_blockreferences::localized_text_reference())
        .block(config_blockreferences::localized_text_reference2())
        .block(config_blockreferences::shared_block())
        .collections(base_config::collections())
        .custom(document! {
            "client": { "new-value": "client available" },
            "server": { "new-server-value": "only available on server" },
        })
        .localization(Localization::new(vec!["en".into(), "es".into()], "en").fallback(true))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
