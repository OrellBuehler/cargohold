use cargohold::{Collection, CollectionAdmin, Error, FieldAdmin, Result, SlugifyArgs, slug, text};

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
                .localized(),
        )
        .field(slug("localizedSharedSlug").use_as_slug("title").localized())
        .field(
            slug("readOnlySlug")
                .use_as_slug("title")
                .admin(FieldAdmin::new().read_only(true)),
        )
        .field(slug("sourcelessSlug"))
        .field(text("test").admin(FieldAdmin::new().read_only(true)))
        .versions(false)
}

// Not ported yet: fields/collections/SlugField/index.ts:25
//
// ({ valueToSlugify }) => valueToSlugify?.toUpperCase()
fn custom_slugify_slugify(_: SlugifyArgs) -> Result<Option<String>> {
    Err(Error::not_implemented(
        "fields/collections/SlugField/index.ts:25",
    ))
}
