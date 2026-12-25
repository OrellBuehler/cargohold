use cargohold::{
    Collection, CollectionAdmin, Labels, UrlArgs,
    js::{Js, Prop},
    relationship, text,
};

pub fn pages() -> Collection {
    Collection::new("pages")
        .labels(Labels::new("Page", "Pages"))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .read_access(|_| true)
        .field(text("title").label("Title").required())
        .field(text("slug").label("Slug").required())
        .field(relationship("form", "forms").label("Form"))
        .frontend_url(|args: UrlArgs| {
            if args.data.prop("slug").is_truthy() {
                Some(format!("/{}", args.data.prop("slug").to_text()))
            } else {
                None
            }
        })
        .versions(false)
}
