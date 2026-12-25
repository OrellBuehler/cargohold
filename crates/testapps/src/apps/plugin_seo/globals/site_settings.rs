use cargohold::{Access, AccessArgs, Error, Global, Result, text};

pub fn site_settings() -> Global {
    Global::new("site-settings")
        .read_access(site_settings_read_access)
        .field(text("title"))
}

// Not ported yet: plugin-seo/globals/SiteSettings.ts:8
//
// ({ req }) => req.user?.email !== 'editor@example.com'
fn site_settings_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "plugin-seo/globals/SiteSettings.ts:8",
    ))
}
