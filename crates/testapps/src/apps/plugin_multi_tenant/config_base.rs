use cargohold::{
    Collection, CollectionAdmin, Error, FilterLocalesArgs, Hierarchy, LocaleConfig, Req, Response,
    Result, text,
};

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

// Not ported yet: plugin-multi-tenant/config.base.ts:88
//
// async (req) => {
//   // Bypass tenant validation to simulate content created before the multi-tenant plugin was installed.
//   await req.payload.db.updateOne({
//     collection: menuItemsSlug,
//     id: String(req.routeParams?.id),
//     data: { tenant: null },
//     returning: false,
//   })
//
//   return Response.json({ success: true })
// }
pub fn post_unassign_tenant_id_handler(_: Req) -> Result<Response> {
    Err(Error::not_implemented(
        "plugin-multi-tenant/config.base.ts:88",
    ))
}

// Not ported yet: plugin-multi-tenant/config.base.ts:165
//
// async ({ locales, req }) => {
//   const tenant = getTenantFromCookie(req.headers, 'text')
//   if (tenant) {
//     const fullTenant = await req.payload.findByID({
//       collection: 'tenants',
//       id: tenant,
//       overrideAccess: true,
//     })
//     if (
//       fullTenant &&
//       Array.isArray(fullTenant.selectedLocales) &&
//       fullTenant.selectedLocales.length > 0
//     ) {
//       if (fullTenant.selectedLocales.includes('allLocales')) {
//         return locales
//       }
//       return locales.filter((locale) =>
//         fullTenant.selectedLocales?.includes(locale.code as any),
//       )
//     }
//   }
//   return locales
// }
pub fn filter_available_locales(_: FilterLocalesArgs) -> Result<Vec<LocaleConfig>> {
    Err(Error::not_implemented(
        "plugin-multi-tenant/config.base.ts:165",
    ))
}
