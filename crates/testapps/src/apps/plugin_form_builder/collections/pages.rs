use cargohold::{Collection, CollectionAdmin, Error, Labels, Result, UrlArgs, relationship, text};

pub fn pages() -> Collection {
    Collection::new("pages")
        .labels(Labels::new("Page", "Pages"))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .read_access(|_| true)
        .field(text("title").label("Title").required())
        .field(text("slug").label("Slug").required())
        .field(relationship("form", "forms").label("Form"))
        .frontend_url(pages_frontend_url)
        .versions(false)
}

// Not ported yet: plugin-form-builder/collections/Pages.ts:36
//
// ({ doc }) => (doc.slug ? `/${doc.slug}` : null)
fn pages_frontend_url(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented(
        "plugin-form-builder/collections/Pages.ts:36",
    ))
}
