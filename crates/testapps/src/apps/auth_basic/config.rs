use cargohold::{AdminConfig, Config, TypescriptConfig, document};

pub fn config(config: Config) -> Config {
    config
        .admin(
            AdminConfig::new().auto_login(false).components(
                document! { "views": { "dashboard": { "Component": "./Dashboard.js" } } },
            ),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
