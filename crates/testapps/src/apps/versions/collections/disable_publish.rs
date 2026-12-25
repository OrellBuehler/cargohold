use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, CollectionVersions, Error, Result, text,
};

pub fn disable_publish() -> Collection {
    Collection::new("disable-publish")
        .create_access(disable_publish_create_access)
        .update_access(disable_publish_update_access)
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .versions(CollectionVersions::new().drafts(true))
}

// Not ported yet: versions/collections/DisablePublish.ts:8
//
// ({ data }) => {
//   return data?._status !== 'published'
// }
fn disable_publish_create_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/collections/DisablePublish.ts:8",
    ))
}

// Not ported yet: versions/collections/DisablePublish.ts:11
//
// ({ data }) => {
//   return data?._status !== 'published'
// }
fn disable_publish_update_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/collections/DisablePublish.ts:11",
    ))
}
