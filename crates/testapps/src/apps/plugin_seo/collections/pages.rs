use cargohold::{
    Access, AccessArgs, Collection, CollectionAdmin, CollectionVersions, Document, Error,
    FieldAdmin, FieldHookArgs, FieldHookOutput, Labels, Position, ReadHookArgs, Result, UrlArgs,
    relationship, tabs, text, unnamed_tab,
};

pub fn pages() -> Collection {
    Collection::new("pages")
        .read_access(pages_read_access)
        .after_read(pages_after_read)
        .labels(Labels::new("Page", "Pages"))
        .admin(CollectionAdmin::new().use_as_title("title"))
        .trash(true)
        .versions(CollectionVersions::new().drafts(true))
        .frontend_url(pages_frontend_url)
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

// Not ported yet: plugin-seo/collections/Pages.ts:8
//
// ({ req }) =>
// req.user?.email === 'editor@example.com'
//   ? {
//       title: {
//         equals: 'Readable page',
//       },
//     }
//   : true
fn pages_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("plugin-seo/collections/Pages.ts:8"))
}

// Not ported yet: plugin-seo/collections/Pages.ts:19
//
// ({ doc, req }) => {
//   if (req.user?.email === 'editor@example.com' && doc.title === 'Test page') {
//     throw new Error('Read hooks should not run for an inaccessible document')
//   }
//
//   return doc
// }
fn pages_after_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("plugin-seo/collections/Pages.ts:19"))
}

// Not ported yet: plugin-seo/collections/Pages.ts:39
//
// ({ doc, req }) => `/${req.locale}/${doc.slug ?? ''}`
fn pages_frontend_url(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented("plugin-seo/collections/Pages.ts:39"))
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
