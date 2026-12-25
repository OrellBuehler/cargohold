use cargohold::{Collection, Document, Error, ReadHookArgs, Result, Upload};

pub fn admin_thumbnail_with_search_queries() -> Collection {
    Collection::new("admin-thumbnail-with-search-queries")
        .after_read(admin_thumbnail_with_search_queries_after_read)
        .upload(
            Upload::new()
                .static_dir("collections/AdminThumbnailWithSearchQueries/test/uploads/media"),
        )
        .versions(false)
}

// Not ported yet: uploads/collections/AdminThumbnailWithSearchQueries/index.ts:14
//
// ({ doc }) => {
//   return {
//     ...doc,
//     // Test that URLs with additional queries are handled correctly
//     thumbnailURL: `/_next/image?url=${doc.url}&w=384&q=5`,
//   }
// }
fn admin_thumbnail_with_search_queries_after_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "uploads/collections/AdminThumbnailWithSearchQueries/index.ts:14",
    ))
}
