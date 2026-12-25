use cargohold::{
    AdminConfig, AutoLogin, Config, LivePreview, Localization, PreviewUrl, TypescriptConfig,
    document,
};

use crate::apps::v4::base_config;

pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new()
                .auto_login(AutoLogin {
                    email: Some("dev@payloadcms.com".into()),
                    password: Some("test".into()),
                    prefill_only: true,
                    ..AutoLogin::default()
                })
                .components(document! {
                    "actions": [
                        "./components/HeaderAction.tsx#HeaderAction",
                        "./components/HeaderAction.tsx#HeaderAction2",
                    ],
                    "beforeNavLinks": ["./views/Components/NavLink.js#ComponentsNavLink"],
                    "settingsMenu": ["./components/SettingsMenuItem.tsx#SettingsMenuItem"],
                    "userMenuSettingsItems": [
                        {
                            "group": "Developer Tools",
                            "items": [
                                "./components/UserMenuSettingsItem.tsx#UserMenuSettingsItem",
                            ],
                        },
                        "./components/UserMenuSettingsItemLegacy.tsx#UserMenuSettingsItemLegacy",
                    ],
                    "views": {
                        "components": {
                            "Component": "./views/Components/index.js#ComponentsView",
                            "path": "/components",
                        },
                    },
                })
                .live_preview(
                    LivePreview::new()
                        .collections(["doc-controls"])
                        .url(PreviewUrl::Url("http://localhost:3000".into())),
                ),
        )
        .collections(base_config::collections())
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
