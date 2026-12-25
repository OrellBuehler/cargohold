use cargohold::{Collection, group, slug, tab, tabs, text};

pub fn slug_field_localized_required() -> Collection {
    Collection::new("slug-localized-required")
        .field(text("title").localized().required())
        .field(slug("slug").localized().use_as_slug("title"))
        .versions(false)
}

pub fn slug_localized_required_siblings() -> Collection {
    Collection::new("slug-localized-required-siblings")
        .field(text("title").required())
        .field(text("optionalTitle").localized())
        .field(text("body").required().localized())
        .field(slug("sharedSlug").localized().use_as_slug("title"))
        .field(
            slug("optionalSlug")
                .localized()
                .use_as_slug("optionalTitle"),
        )
        .field(slug("fallbackSlug").localized())
        .versions(false)
}

pub fn slug_localized_required_nested_group() -> Collection {
    Collection::new("slug-localized-required-nested-group")
        .field(text("title").required())
        .field(group("content").field(slug("slug").localized().required()))
        .field(slug("slug").localized().required().use_as_slug("title"))
        .versions(false)
}

pub fn slug_localized_required_nested_tab() -> Collection {
    Collection::new("slug-localized-required-nested-tab")
        .field(text("title").required())
        .field(tabs().tab(tab("content").field(slug("slug").localized().required())))
        .field(slug("slug").localized().required().use_as_slug("title"))
        .versions(false)
}
