use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, CollectionVersions, Error, Result, text,
    textarea,
};

pub fn version_posts() -> Collection {
    Collection::new("version-posts")
        .read_access(version_posts_read_access)
        .read_versions_access(version_posts_read_versions_access)
        .admin(
            CollectionAdmin::new()
                .default_columns(["title", "description", "createdAt"])
                .use_as_title("title"),
        )
        .field(text("title").label("Title").localized().required().unique())
        .field(textarea("description").label("Description").required())
        .versions(CollectionVersions::new().drafts(false).max_per_doc(2))
}

// Not ported yet: versions/collections/Versions.ts:8
//
// ({ req: { user } }) => {
//   if (user) {
//     return true
//   }
//
//   return false
// }
fn version_posts_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("versions/collections/Versions.ts:8"))
}

// Not ported yet: versions/collections/Versions.ts:15
//
// ({ req: { user } }) => Boolean(user)
fn version_posts_read_versions_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "versions/collections/Versions.ts:15",
    ))
}
