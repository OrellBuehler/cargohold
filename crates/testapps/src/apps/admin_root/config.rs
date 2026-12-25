use cargohold::{AdminConfig, AutoLogin, Config, Routes, Theme, TypescriptConfig, document};

use crate::apps::admin_root::{collections::posts, globals::menu};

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
                    "views": {
                        "CustomDefaultView": {
                            "Component": "/CustomView/index.js#CustomView",
                            "path": "/custom-view",
                        },
                    },
                })
                .theme(Theme::Dark),
        )
        .collection(posts::posts_collection())
        .cors(["http://localhost:3000", "http://localhost:3001"])
        .global(menu::menu_global())
        .routes(Routes {
            admin: "/".into(),
            ..Routes::default()
        })
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
