use cargohold::{Collection, CollectionAdmin, CollectionVersions, text, upload};

pub fn draft_posts() -> Collection {
    Collection::new("draft-posts")
        .admin(
            CollectionAdmin::new()
                .group("Dashboard Data")
                .use_as_thumbnail("cover")
                .use_as_title("title"),
        )
        .field(text("title").required())
        .field(upload("cover", "media"))
        .versions(CollectionVersions::new().drafts(true))
}
