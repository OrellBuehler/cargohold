use cargohold::{Collection, CollectionAdmin, CollectionVersions, Labels, text};

pub fn posts() -> Collection {
    Collection::new("posts")
        .labels(Labels::new("Post", "Posts"))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .trash(true)
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").label("Title").required())
        .field(text("excerpt").label("Excerpt"))
        .field(text("slug").localized())
}
