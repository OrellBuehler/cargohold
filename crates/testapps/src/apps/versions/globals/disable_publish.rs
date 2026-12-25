use cargohold::{Access, AccessArgs, Error, Global, GlobalVersions, Result, text};

pub fn disable_publish_global() -> Global {
    Global::new("disable-publish-global")
        .update_access(disable_publish_global_update_access)
        .field(text("title"))
        .versions(GlobalVersions::new().drafts(true))
}

// Not ported yet: versions/globals/DisablePublish.ts:8
//
// ({ data }) => {
//   return data?._status !== 'published'
// }
fn disable_publish_global_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/globals/DisablePublish.ts:8",
    ))
}
