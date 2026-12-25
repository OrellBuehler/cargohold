use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, Error, Labels, Result, checkbox, join, json,
    select, text,
};

// Not ported yet: plugin-multi-tenant/collections/Tenants.ts:5
//
// ({ req }) => {
//   // admins can access all tenants
//   if (req?.user?.roles?.includes('admin')) {
//     return true
//   }
//
//   if (req.user) {
//     // Filter tenants where user has 'admin' tenantRole
//     const adminTenants = (
//       (req.user.tenants as Array<{ tenant: { id: string } | string; tenantRole?: string }>) || []
//     )
//       .filter((t) => t.tenantRole === 'admin')
//       .map((t) => (typeof t.tenant === 'string' ? t.tenant : t.tenant?.id))
//       .filter(Boolean)
//
//     // User can access tenants where they have 'admin' tenantRole OR public tenants
//     if (adminTenants.length > 0) {
//       return {
//         or: [
//           {
//             id: {
//               in: adminTenants,
//             },
//           },
//           {
//             isPublic: {
//               equals: true,
//             },
//           },
//         ],
//       }
//     }
//
//     // authenticated user with no tenants has no access
//     return false
//   }
//
//   // unauthenticated — allow access to public tenants only
//   return {
//     isPublic: {
//       equals: true,
//     },
//   }
// }
fn tenant_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "plugin-multi-tenant/collections/Tenants.ts:5",
    ))
}

pub fn tenants() -> Collection {
    Collection::new("tenants")
        .read_access(tenant_access)
        .create_access(tenant_access)
        .update_access(tenant_access)
        .delete_access(tenant_access)
        .labels(Labels::new("Tenant", "Tenants"))
        .admin(
            CollectionAdmin::new()
                .use_as_title("name")
                .group("Administrative"),
        )
        .field(text("name").label("Name").required())
        .field(text("domain").required())
        .field(join("users", "users", "tenants.tenant"))
        .field(checkbox("isPublic").label("Public Tenant"))
        .field(
            select(
                "selectedLocales",
                [
                    ("allLocales", "All Locales"),
                    ("en", "English"),
                    ("es", "Spanish"),
                    ("fr", "French"),
                ],
            )
            .has_many(true)
            .default_value(json!(["allLocales"])),
        )
        .versions(false)
}
