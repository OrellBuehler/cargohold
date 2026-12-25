use cargohold::{Collection, CollectionAdmin, FieldAdmin, SlugifyArgs, slug, text};

pub fn slug_field() -> Collection {
    Collection::new("slug-fields")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(slug("slug").use_as_slug("title"))
        .field(text("localizedTitle").localized())
        .field(
            slug("customSlugify")
                .slugify(custom_slugify_slugify)
                .use_as_slug("title")
                .required(),
        )
        .field(
            slug("localizedSlug")
                .use_as_slug("localizedTitle")
                .localized()
                .optional(),
        )
        .field(
            slug("localizedSharedSlug")
                .use_as_slug("title")
                .localized()
                .optional(),
        )
        .field(
            slug("readOnlySlug")
                .use_as_slug("title")
                .admin(FieldAdmin::new().read_only(true))
                .optional(),
        )
        .field(slug("sourcelessSlug").optional())
        .field(text("test").admin(FieldAdmin::new().read_only(true)))
        .versions(false)
}

fn custom_slugify_slugify(args: SlugifyArgs) -> Option<String> {
    Some(args.value_to_slugify?.as_str()?.to_uppercase())
}
