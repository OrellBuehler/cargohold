use cargohold::{AccessArgs, Collection, CollectionAdmin, CollectionVersions, text, textarea};

pub fn version_posts() -> Collection {
    Collection::new("version-posts")
        .read_access(version_posts_read_access)
        .read_versions_access(|args: AccessArgs| args.req.user.is_some())
        .admin(
            CollectionAdmin::new()
                .default_columns(["title", "description", "createdAt"])
                .use_as_title("title"),
        )
        .field(text("title").label("Title").localized().required().unique())
        .field(textarea("description").label("Description").required())
        .versions(CollectionVersions::new().drafts(false).max_per_doc(2))
}

fn version_posts_read_access(args: AccessArgs) -> bool {
    if args.req.user.is_some() {
        return true;
    }
    false
}
