use cargohold::{AdminConfig, Config, Endpoint, Localization, TypescriptConfig, document};

use crate::apps::plugin_multi_tenant::config_base;

// Not ported yet: plugins (multiTenantPlugin), plugin-multi-tenant/config.base.ts:102
pub fn config(config: Config) -> Config {
    config
        .collections(config_base::collections())
        .admin(AdminConfig::new().auto_login(false).components(document! {
            "beforeLogin": ["/components/BeforeLogin/index.js#BeforeLogin"],
            "graphics": { "Logo": "/components/Logo/index.js#Logo" },
            "providers": [
                "/components/ConditionalWrapperProvider/index.js#ConditionalWrapperProvider",
            ],
        }))
        .endpoint(Endpoint::post(
            "/unassign-tenant/:id",
            config_base::post_unassign_tenant_id_handler,
        ))
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "fr".into()], "en")
                .filter_available_locales(config_base::filter_available_locales),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
