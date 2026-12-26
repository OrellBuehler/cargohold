use cargohold::{
    Access, Collection, CollectionAdmin, FilterLocalesArgs, FindById, Hierarchy, IdType, LocalApi,
    LocaleConfig, Req, Response, Result, Value,
    db::{DbContext, UpdateOne},
    document,
    js::{Js, Listed, Prop, locales_of},
    json, json_response,
    plugins::multi_tenant::{AccessResultArgs, get_tenant_from_cookie},
    text,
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

pub fn multi_tenant_posts_access_result_override(args: AccessResultArgs) -> Access {
    args.access_result
}

pub async fn filter_available_locales(args: FilterLocalesArgs) -> Result<Vec<LocaleConfig>> {
    let tenant = get_tenant_from_cookie(&args.req.headers, IdType::Text);
    if tenant.is_truthy() {
        let full_tenant = args
            .req
            .cms
            .find_by_id(FindById::new("tenants", tenant.to_id()).override_access(true))
            .await?;
        if full_tenant.is_some()
            && full_tenant.prop("selectedLocales").is_array()
            && full_tenant.prop("selectedLocales").length().to_number() > 0.0
        {
            if full_tenant.prop("selectedLocales").includes("allLocales") {
                return Ok(args.locales);
            }
            return Ok(locales_of(
                &args.locales,
                args.locales.listed().list().map(|items| {
                    items
                        .iter()
                        .filter(|locale| {
                            full_tenant
                                .prop("selectedLocales")
                                .includes(locale.prop("code"))
                        })
                        .cloned()
                        .collect::<Value>()
                }),
            ));
        }
    }
    Ok(args.locales)
}
