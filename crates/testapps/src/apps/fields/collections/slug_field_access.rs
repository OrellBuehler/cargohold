use cargohold::{Collection, slug, text};

pub fn slug_field_access() -> Collection {
    Collection::new("slug-field-access")
        .create_access(|_| true)
        .read_access(|_| false)
        .update_access(|_| true)
        .field(text("title"))
        .field(slug("slug").not_unique().use_as_slug("title"))
        .field(text("localizedTitle").localized())
        .field(
            slug("localizedSlug")
                .not_unique()
                .localized()
                .use_as_slug("localizedTitle"),
        )
        .field(slug("sourcelessSlug").not_unique())
}
