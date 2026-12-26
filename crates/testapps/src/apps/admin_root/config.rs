use std::env;

use cargohold::{
    AdminConfig, AutoLogin, Config, Cors, Origins, Routes, Theme, TypescriptConfig, document,
    js::Js,
};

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
        .cors(Cors {
            origins: Origins::List(vec![
                format!(
                    "http://localhost:{}",
                    env::var("PORT").ok().truthy_or("3000").to_text()
                ),
                "http://localhost:3001".to_string(),
            ]),
            headers: Vec::new(),
        })
        .global(menu::menu_global())
        .routes(Routes {
            admin: "/".into(),
            ..Routes::default()
        })
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
