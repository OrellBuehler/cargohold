use cargohold::{
    Access, AccessArgs, AdminAccessArgs, BaseAccess, Collection, CollectionAccess, Config, Error,
    Global, GlobalAccess, Result, TypescriptConfig, field, text,
};

// Not ported yet: base-access/config.ts:18
//
// ({ slug, req }) => {
//   if (req.headers.get(denyHeader) === 'true' && slug === 'users') {
//     return false
//   }
//
//   return true
// }
fn admin(_: AdminAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("base-access/config.ts:18"))
}

// Not ported yet: base-access/config.ts:25
//
// ({ slug, req }) => {
//   if (req.headers.get(denyHeader) === 'true' && (slug === postsSlug || slug === 'users')) {
//     return false
//   }
//
//   return true
// }
fn create(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("base-access/config.ts:25"))
}

// Not ported yet: base-access/config.ts:32
//
// ({ slug, req }) => {
//   const tenant = req.headers.get(tenantHeader)
//
//   if (slug === postsSlug && tenant) {
//     return {
//       tenant: {
//         equals: tenant,
//       },
//     }
//   }
//
//   return true
// }
fn read(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("base-access/config.ts:32"))
}

// Not ported yet: base-access/config.ts:45
//
// ({ slug, req }) => {
//   if (req.headers.get(denyHeader) === 'true' && slug === postsSlug) {
//     return false
//   }
//
//   return true
// }
fn update(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("base-access/config.ts:45"))
}

// Not ported yet: base-access/config.ts:54
//
// ({ slug, req }) => {
//   if (req.headers.get(denyHeader) === 'true' && slug === settingsSlug) {
//     return false
//   }
//
//   return true
// }
fn update_2(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("base-access/config.ts:54"))
}

fn base_access_posts() -> Collection {
    Collection::new("base-access-posts")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| field("status").equals("published"))
        .update_access(|_| true)
        .field(text("title"))
        .field(text("tenant"))
        .field(text("status"))
        .versions(false)
}

fn base_access_settings() -> Global {
    Global::new("base-access-settings")
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .base_access(
            BaseAccess::new()
                .collections(
                    CollectionAccess::default()
                        .admin(admin)
                        .create(create)
                        .read(read)
                        .update(update),
                )
                .globals(GlobalAccess::default().update(update_2)),
        )
        .collection(base_access_posts())
        .global(base_access_settings())
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
