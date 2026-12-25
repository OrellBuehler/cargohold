use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, CollectionVersions, Document, Error,
    FieldAdmin, FieldHookArgs, FieldHookOutput, Labels, Position, ReadHookArgs, Result, UrlArgs,
    field,
    js::{Js, Prop},
    relationship, tabs, text, unnamed_tab,
};

pub fn pages() -> Collection {
    Collection::new("pages")
        .read_access(|args: AccessArgs| {
            if args.req.user.prop("email").is("editor@example.com") {
                Access::Where(field("title").equals("Readable page"))
            } else {
                Access::Allow
            }
        })
        .after_read(pages_after_read)
        .labels(Labels::new("Page", "Pages"))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .trash(true)
        .versions(CollectionVersions::new().drafts(true))
        .frontend_url(|args: UrlArgs| {
            Some(format!(
                "/{}/{}",
                args.req.locale.to_text(),
                args.data.prop("slug").defined_or("").to_text()
            ))
        })
        .field(
            tabs().tab(
                unnamed_tab("General")
                    .field(text("title").label("Title").required())
                    .field(text("excerpt").label("Excerpt"))
                    .field(
                        relationship("featuredMedia", "media")
                            .after_change(featured_media_after_change),
                    ),
            ),
        )
        .field(
            text("slug")
                .required()
                .admin(FieldAdmin::new().position(Position::Sidebar)),
        )
}

fn pages_after_read(args: ReadHookArgs) -> Result<Option<Document>> {
    if args.req.user.prop("email").is("editor@example.com")
        && args.doc.prop("title").is("Test page")
    {
        return Err(
            Error::internal("Read hooks should not run for an inaccessible document")
                .with_name("Error"),
        );
    }
    Ok(Some(args.doc))
}

// Not ported yet: plugin-seo/collections/Pages.ts:64
//
// ({ previousValue, value, req }) => {
//   if (
//     previousValue === value &&
//     previousValue !== null &&
//     previousValue !== undefined
//   ) {
//     req.context.identicalCount = ((req.context.identicalCount as number) || 0) + 1
//   }
//
//   return value
// }
fn featured_media_after_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("plugin-seo/collections/Pages.ts:64"))
}
