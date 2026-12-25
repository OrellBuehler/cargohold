use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, Error, Result, UrlArgs, document, text,
    textarea,
};

pub fn format_doc_url() -> Collection {
    Collection::new("format-doc-url")
        .admin(
            CollectionAdmin::new()
                .components(document! {
                    "Icon": "/components/CustomIcon.tsx#CustomIcon",
                    "beforeListTable": [
                        {
                            "path": "/components/BeforeList/index.js#SelectFormatDocURLButton",
                        },
                    ],
                })
                .format_doc_url(format_doc_url_format_doc_url),
        )
        .trash(true)
        .versions(CollectionVersions::new().drafts(true))
        .field(text("title").required())
        .field(textarea("description"))
}

// Not ported yet: admin/collections/FormatDocURL/index.ts:15
//
// ({ doc, defaultURL, req, collectionSlug, viewType }) => {
//   // Disable linking for documents with title 'no-link'
//   if (doc.title === 'no-link') {
//     return null
//   }
//
//   // Custom link for documents with title 'custom-link'
//   if (doc.title === 'custom-link') {
//     return '/custom-destination'
//   }
//
//   // Example: Add query params based on user email (fallback for normal cases)
//   if (
//     req.user?.email === 'dev@payloadcms.com' &&
//     viewType !== 'trash' &&
//     doc._status === 'draft'
//   ) {
//     return defaultURL + '?admin=true'
//   }
//
//   // Example: Different behavior in trash view (check this before user-specific logic)
//   if (viewType === 'trash') {
//     return defaultURL + '?from=trash'
//   }
//
//   // Example: Collection-specific behavior for published docs
//   if (collectionSlug === 'format-doc-url' && doc._status === 'published') {
//     return defaultURL + '?published=true'
//   }
//
//   // For all other documents, just return the default URL
//   return defaultURL
// }
fn format_doc_url_format_doc_url(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented(
        "admin/collections/FormatDocURL/index.ts:15",
    ))
}
