use cargohold::{
    Collection, CollectionAdmin, FilterLocalesArgs, FindById, Hierarchy, IdType, LocalApi,
    LocaleConfig, Plugin, Req, Response, Result,
    db::{DbContext, UpdateOne},
    document,
    js::{Js, Prop},
    json, json_response,
    plugins::multi_tenant::{
        AccessResultArgs, MultiTenantOptions, TenantCollection, TenantsArrayFieldOptions,
        get_tenant_from_cookie, multi_tenant_plugin,
    },
    select, text,
};
use http::StatusCode;

use crate::apps::plugin_multi_tenant::collections::{
    autosave_global, media, menu, menu_items, multi_tenant_posts, relationships, tenants, users,
};

pub fn collections() -> Vec<Collection> {
    vec![
        tenants::tenants(),
        users::users(),
        menu_items::menu_items(),
        menu::menu(),
        autosave_global::autosave_global(),
        relationships::relationships(),
        multi_tenant_posts::multi_tenant_posts(),
        media::media(),
        not_tenanted(),
        folders(),
    ]
}

fn not_tenanted() -> Collection {
    Collection::new("notTenanted")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name"))
        .versions(false)
}

fn folders() -> Collection {
    Collection::new("folders")
        .hierarchy(Hierarchy::new().parent_field_name("folder"))
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(text("name").required())
        .versions(false)
}

pub async fn post_unassign_tenant_id_handler(req: Req) -> Result<Response> {
    let id = req.route_params.prop("id").to_id();
    let update = UpdateOne::new("food-items", document! { "tenant": null })
        .id(id)
        .returning(false);
    req.cms.db.update_one(&DbContext::default(), update).await?;
    json_response(StatusCode::OK, &json!({ "success": true }))
}

pub async fn filter_available_locales(args: FilterLocalesArgs) -> Result<Vec<LocaleConfig>> {
    let FilterLocalesArgs { locales, req } = args;
    let Some(tenant) = get_tenant_from_cookie(&req.headers, IdType::Text) else {
        return Ok(locales);
    };
    let find = FindById::new("tenants", tenant).override_access(true);
    let tenant = req.cms.find_by_id(find).await?;
    let selected = tenant.prop("selectedLocales").cloned();
    if selected.length().unwrap_or_default() == 0 || selected.includes("allLocales") {
        return Ok(locales);
    }
    let locales = locales.into_iter();
    Ok(locales
        .filter(|locale| selected.includes(&locale.code))
        .collect())
}

pub fn multi_tenant() -> Plugin {
    multi_tenant_plugin(
        MultiTenantOptions::new()
            .user_has_access_to_all_tenants(|user| user.get("roles").includes("admin"))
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
                    .access_result_override(|args: AccessResultArgs| args.access_result)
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
    )
}
