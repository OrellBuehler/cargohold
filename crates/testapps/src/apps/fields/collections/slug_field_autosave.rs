use cargohold::{Collection, CollectionAdmin, CollectionVersions, Drafts, slug, text};

pub fn slug_field_autosave() -> Collection {
    Collection::new("slug-autosave")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title"))
        .field(slug("slug").use_as_slug("title"))
        .field(text("localizedTitle").localized())
        .field(
            slug("localizedSlug")
                .use_as_slug("localizedTitle")
                .localized(),
        )
        .versions(CollectionVersions::new().drafts(Drafts::new().autosave(true)))
}
