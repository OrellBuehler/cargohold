use cargohold::{
    Access, AccessArgs, Block, Collection, CollectionAdmin, Error, FieldAdmin, FieldComponents,
    Position, Result, document,
    js::{Js, Prop},
    relationship, rich_text,
    richtext::{blocks_feature, lexical},
    text,
};

// Not ported yet: plugin-multi-tenant/collections/MenuItems.ts:7
//
// ({ req }) => {
//   // admins can access all tenants
//   if (req?.user?.roles?.includes('admin')) {
//     return true
//   }
//
//   if (req.user) {
//     const assignedTenants = getUserTenantIDs(req.user, {
//       tenantsArrayFieldName: 'tenants',
//       tenantsArrayTenantFieldName: 'tenant',
//     })
//
//     // if the user has assigned tenants, add id constraint
//     if (assignedTenants.length > 0) {
//       return {
//         or: [
//           {
//             tenant: {
//               in: assignedTenants,
//             },
//           },
//           {
//             'tenant.isPublic': {
//               equals: true,
//             },
//           },
//         ],
//       }
//     }
//   }
//
//   // if the user has no assigned tenants, return a filter that allows access to public tenants
//   return {
//     'tenant.isPublic': {
//       equals: true,
//     },
//   }
// }
fn collection_tenant_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "plugin-multi-tenant/collections/MenuItems.ts:7",
    ))
}

// Not ported yet: plugin-multi-tenant/collections/MenuItems.ts:46
//
// ({ req }) => {
//   // admins can update all tenants
//   if (req?.user?.roles?.includes('admin')) {
//     return true
//   }
//
//   if (req.user) {
//     const assignedTenants = getUserTenantIDs(req.user, {
//       tenantsArrayFieldName: 'tenants',
//       tenantsArrayTenantFieldName: 'tenant',
//     })
//
//     // if the user has assigned tenants, add id constraint
//     if (assignedTenants.length > 0) {
//       return {
//         tenant: {
//           in: assignedTenants,
//         },
//       }
//     }
//   }
//
//   return false
// }
fn collection_tenant_update_and_delete_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "plugin-multi-tenant/collections/MenuItems.ts:46",
    ))
}

pub fn menu_items() -> Collection {
    Collection::new("food-items")
        .read_access(collection_tenant_read_access)
        .create_access(|args: AccessArgs| {
            args.req.user.prop("roles").includes("admin")
                || args.req.user.prop("tenants").length().is_truthy()
        })
        .update_access(collection_tenant_update_and_delete_access)
        .delete_access(collection_tenant_update_and_delete_access)
        .admin(
            CollectionAdmin::new()
                .use_as_title("name")
                .group("Tenant Collections"),
        )
        .field(text("name").required())
        .field(text("localizedName").localized())
        .field(rich_text("content").editor(lexical().features_with(|args| {
            let mut features = args.default_features;
            features.push(blocks_feature().block(block_with_relationship()).into());
            features
        })))
        .field(
            relationship(
                "polymorphicRelationship",
                ["relationships", "food-items", "notTenanted"],
            )
            .admin(FieldAdmin::new().appearance("drawer")),
        )
        .field(
            relationship("_h_folders", "folders")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .components(FieldComponents {
                            field: Some("@payloadcms/ui#NullField".into()),
                            ..FieldComponents::default()
                        }),
                )
                .custom(document! { "hierarchy": { "injectHeaderButton": true } })
                .has_many(false)
                .index()
                .label("Folder"),
        )
        .versions(false)
}

fn block_with_relationship() -> Block {
    Block::new("block-with-relationship").field(relationship("relationship", "food-menu"))
}
