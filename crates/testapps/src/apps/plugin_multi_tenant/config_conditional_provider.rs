use cargohold::{
    AdminConfig, Config, Endpoint, Localization, TypescriptConfig, User, document,
    js::{Js, Prop},
    plugins::multi_tenant::{
        MultiTenantOptions, TenantCollection, TenantsArrayFieldOptions, multi_tenant_plugin,
    },
    select,
};

use crate::apps::plugin_multi_tenant::config_base;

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
        .plugin(multi_tenant_plugin(
            MultiTenantOptions::new()
                .user_has_access_to_all_tenants(|user: User| user.prop("roles").includes("admin"))
                .use_tenants_collection_access(false)
                .tenants_array_field(
                    TenantsArrayFieldOptions::new().row_fields([select(
                        "tenantRole",
                        [("admin", "Admin"), ("member", "Member")],
                    )
                    .default_value("admin")
                    .save_to_jwt()]),
                )
                .collection("folders", TenantCollection::new())
                .collection(
                    "food-items",
                    TenantCollection::new().use_tenant_access(false),
                )
                .collection("food-menu", TenantCollection::new().is_global(true))
                .collection("autosave-global", TenantCollection::new().is_global(true))
                .collection("relationships", TenantCollection::new())
                .collection(
                    "multi-tenant-posts",
                    TenantCollection::new()
                        .access_result_override(
                            config_base::multi_tenant_posts_access_result_override,
                        )
                        .tenant_field_overrides(|field| field.has_many(true)),
                )
                .collection("media", TenantCollection::new())
                .translation(
                    "en",
                    document! {
                        "field-assignedTenant-label": "Site",
                        "nav-tenantSelector-label": "Filter by Site",
                        "assign-tenant-button-label": "Assign Site",
                    },
                ),
        ))
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "fr".into()], "en")
                .filter_available_locales(config_base::filter_available_locales),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
