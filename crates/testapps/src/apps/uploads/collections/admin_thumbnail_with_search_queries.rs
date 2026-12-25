use cargohold::{
    Collection, ReadHookArgs, Upload,
    js::{Assign, Js, Prop},
};

pub fn admin_thumbnail_with_search_queries() -> Collection {
    Collection::new("admin-thumbnail-with-search-queries")
        .after_read(|args: ReadHookArgs| {
            Some(args.doc.clone().with(
                "thumbnailURL",
                format!(
                    "/_next/image?url={}&w=384&q=5",
                    args.doc.prop("url").to_text()
                ),
            ))
        })
        .upload(
            Upload::new()
                .static_dir("collections/AdminThumbnailWithSearchQueries/test/uploads/media"),
        )
        .versions(false)
}
