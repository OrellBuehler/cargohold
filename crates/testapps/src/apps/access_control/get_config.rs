use cargohold::{
    Access, AccessArgs, AdminAccessArgs, BeforeDeleteArgs, Error, FieldAccessArgs, Result,
};

// Not ported yet: access-control/getConfig.ts:69
//
// ({ req: { user }, siblingData }) => {
//   if (user) {
//     return true
//   }
//   if (siblingData?.allowPublicReadability) {
//     return true
//   }
//
//   return false
// }
pub fn public_readability_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("access-control/getConfig.ts:69"))
}

// Not ported yet: access-control/getConfig.ts:92
//
// ({ req: { headers } }) => {
//   return !!headers && headers.get('authorization') === requestHeaders.get('authorization')
// }
pub fn use_request_headers_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:92"))
}

// Not ported yet: access-control/getConfig.ts:123
//
// ({ id, slug }) =>
// slug !== inheritedReadVersionsSlug || inheritedReadVersionsAllowedVersionID === undefined
//   ? true
//   : id === inheritedReadVersionsAllowedVersionID
pub fn read_versions(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:123"))
}

// Not ported yet: access-control/getConfig.ts:149
//
// async ({ req }) => {
//   if (req.user?.email === nonAdminEmail) {
//     return false
//   }
//
//   return new Promise((resolve) => {
//     // Simulate a request to an external service to determine access, i.e. another instance of Payload
//     setTimeout(resolve, 50, true) // set to 'true' or 'false' here to simulate the response
//   })
// }
pub fn users_admin_access(_: AdminAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("access-control/getConfig.ts:149"))
}

// Not ported yet: access-control/getConfig.ts:159
//
// ({ req }) => {
//   if (req.user && req.user.collection === 'users') {
//     // admin users can only unlock themselves
//     return {
//       id: {
//         equals: req.user.id,
//       },
//     }
//   }
//
//   return false
// }
pub fn users_unlock_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:159"))
}

// Not ported yet: access-control/getConfig.ts:178
//
// ({ req }) => Boolean(isUser(req.user) && req.user?.roles?.includes('admin'))
pub fn roles_create_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("access-control/getConfig.ts:178"))
}

// Not ported yet: access-control/getConfig.ts:180
//
// ({ req }) => {
//   return Boolean(isUser(req.user) && req.user?.roles?.includes('admin'))
// }
pub fn roles_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("access-control/getConfig.ts:180"))
}

// Not ported yet: access-control/getConfig.ts:206
//
// ({ req }) => (req.user ? true : { title: { not_equals: 'archived' } })
pub fn posts_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:206"))
}

// Not ported yet: access-control/getConfig.ts:531
//
// ({ req }) =>
// req.user
//   ? true
//   : {
//       name: {
//         not_equals: 'archived',
//       },
//     }
pub fn user_restricted_collection_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:531"))
}

// Not ported yet: access-control/getConfig.ts:539
//
// ({ req }) => ({
//   name: {
//     equals: req.user?.email,
//   },
// })
pub fn user_restricted_collection_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:539"))
}

// Not ported yet: access-control/getConfig.ts:583
//
// ({ req: { user } }) => {
//   if (user) {
//     return true
//   }
//
//   return {
//     hidden: {
//       not_equals: true,
//     },
//   }
// }
pub fn restricted_versions_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:583"))
}

// Not ported yet: access-control/getConfig.ts:594
//
// ({ req: { user } }) => {
//   if (user) {
//     return true
//   }
//
//   return {
//     'version.hidden': {
//       not_equals: true,
//     },
//   }
// }
pub fn restricted_versions_read_versions_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:594"))
}

// Not ported yet: access-control/getConfig.ts:622
//
// ({ req: { user } }) => {
//   if (user) {
//     return true
//   }
//   return false
// }
pub fn restricted_versions_admin_panel_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:622"))
}

// Not ported yet: access-control/getConfig.ts:717
//
// (args) => {
//   if (args?.doc?.lockTitle) {
//     return false
//   }
//   return true
// }
pub fn approved_title_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("access-control/getConfig.ts:717"))
}

// Not ported yet: access-control/getConfig.ts:734
//
// ({ id, req }) => {
//   const beforeDeleteCalls = req.context.beforeDeleteCalls
//
//   if (Array.isArray(beforeDeleteCalls)) {
//     beforeDeleteCalls.push(id)
//   }
// }
pub fn doc_level_access_before_delete(_: BeforeDeleteArgs) -> Result<()> {
    Err(Error::not_implemented("access-control/getConfig.ts:734"))
}

// Not ported yet: access-control/getConfig.ts:804
//
// ({ req: { user } }) => {
//   if (user) {
//     return true
//   }
//
//   return {
//     hidden: {
//       not_equals: true,
//     },
//   }
// }
pub fn hidden_access_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:804"))
}

// Not ported yet: access-control/getConfig.ts:833
//
// ({ req: { user } }) => {
//   if (user) {
//     return true
//   }
//
//   return {
//     hidden: {
//       not_equals: true,
//     },
//   }
// }
pub fn hidden_access_count_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:833"))
}

// Not ported yet: access-control/getConfig.ts:885
//
// ({ id }) =>
// id
//   ? id === inheritedReadVersionsAllowedID
//   : {
//       secret: {
//         equals: 'allowed',
//       },
//     }
pub fn inherited_read_versions_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:885"))
}

// Not ported yet: access-control/getConfig.ts:949
//
// ({ data }) => {
//   return !data?.isRestricted
// }
pub fn restricted_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("access-control/getConfig.ts:949"))
}

// Not ported yet: access-control/getConfig.ts:971
//
// ({ req: { user } }) => {
//   if (isUser(user) && user.roles?.includes('admin')) {
//     return { userRole: { equals: 'admin' } }
//   }
//   return false
// }
pub fn where_cache_same_delete_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:971"))
}

// Not ported yet: access-control/getConfig.ts:977
//
// ({ req: { user } }) => {
//   if (isUser(user) && user.roles?.includes('admin')) {
//     return { userRole: { equals: 'admin' } }
//   }
//   return false
// }
pub fn where_cache_same_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:977"))
}

// Not ported yet: access-control/getConfig.ts:983
//
// ({ req: { user } }) => {
//   if (isUser(user) && user.roles?.includes('admin')) {
//     return { userRole: { equals: 'admin' } }
//   }
//   return false
// }
pub fn where_cache_same_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:983"))
}

// Not ported yet: access-control/getConfig.ts:1011
//
// ({ req: { user } }) => {
//   if (isUser(user) && user.roles?.includes('admin')) {
//     return { deleteRole: { equals: 'admin' } }
//   }
//   return false
// }
pub fn where_cache_unique_delete_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:1011"))
}

// Not ported yet: access-control/getConfig.ts:1017
//
// ({ req: { user } }) => {
//   if (isUser(user) && user.roles?.includes('admin')) {
//     return { readRole: { equals: 'admin' } }
//   }
//   return false
// }
pub fn where_cache_unique_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:1017"))
}

// Not ported yet: access-control/getConfig.ts:1023
//
// ({ req: { user } }) => {
//   if (isUser(user) && user.roles?.includes('admin')) {
//     return { updateRole: { equals: 'admin' } }
//   }
//   return false
// }
pub fn where_cache_unique_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:1023"))
}

// Not ported yet: access-control/getConfig.ts:1068
//
// async ({ req: { user } }) => {
//   // Simulate async permission check
//   await new Promise((resolve) => setTimeout(resolve, 1))
//   return Boolean(isUser(user) && user.roles?.includes('admin'))
// }
pub fn parent_field_read_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("access-control/getConfig.ts:1068"))
}

// Not ported yet: access-control/getConfig.ts:1073
//
// async ({ req: { user } }) => {
//   await new Promise((resolve) => setTimeout(resolve, 1))
//   return Boolean(isUser(user) && user.roles?.includes('admin'))
// }
pub fn parent_field_update_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("access-control/getConfig.ts:1073"))
}

// Not ported yet: access-control/getConfig.ts:1118
//
// ({ req: { user } }) => (user ? true : { status: { equals: 'published' } })
pub fn access_relation_parent_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:1118"))
}

// Not ported yet: access-control/getConfig.ts:1141
//
// ({ req: { user } }) => (user ? true : { createdAt: { exists: true } })
pub fn access_relation_child_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:1141"))
}

// Not ported yet: access-control/getConfig.ts:1167
//
// ({ req: { user } }) => (user ? true : { isPublic: { equals: true } })
pub fn self_referential_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:1167"))
}

// Not ported yet: access-control/getConfig.ts:1191
//
// ({ id }) =>
// id
//   ? false
//   : {
//       visible: {
//         equals: true,
//       },
//     }
pub fn inherited_read_versions_global_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:1191"))
}

// Not ported yet: access-control/getConfig.ts:1270
//
// async ({ req: { payload } }) => {
//   const access = await payload.findGlobal({ slug: 'settings', overrideAccess: true })
//   return Boolean(access.test)
// }
pub fn test_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:1270"))
}

// Not ported yet: access-control/getConfig.ts:1296
//
// ({ data, req }) => data?.name === req.user?.email
pub fn user_restricted_global_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("access-control/getConfig.ts:1296"))
}
