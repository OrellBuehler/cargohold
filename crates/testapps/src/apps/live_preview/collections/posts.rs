use cargohold::{
    Access, Collection, CollectionAdmin, Error, FieldAdmin, FilterOptions, FilterOptionsArgs,
    Position, Result, UrlArgs, blocks, group, relationship, tabs, text, textarea, unnamed_tab,
    upload,
};

use crate::apps::live_preview::{
    blocks::{archive_block, call_to_action, content, media_block},
    fields::hero,
};

pub fn posts() -> Collection {
    Collection::new("posts")
        .read_access(|_| true)
        .create_access(|_| true)
        .update_access(|_| true)
        .delete_access(|_| true)
        .trash(true)
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns(["id", "title", "slug", "createdAt"])
                .preview(posts_preview),
        )
        .field(
            text("slug")
                .required()
                .admin(FieldAdmin::new().position(Position::Sidebar)),
        )
        .field(
            relationship("tenant", "tenants").admin(FieldAdmin::new().position(Position::Sidebar)),
        )
        .field(text("title").required())
        .field(
            tabs()
                .tab(unnamed_tab("Hero").field(hero::hero()))
                .tab(
                    unnamed_tab("Content")
                        .field(
                            blocks("layout")
                                .block(call_to_action::call_to_action())
                                .block(content::content())
                                .block(media_block::media_block())
                                .block(archive_block::archive()),
                        )
                        .field(
                            relationship("relatedPosts", "posts")
                                .has_many(true)
                                .filter_options(FilterOptions::function(
                                    related_posts_filter_options,
                                )),
                        ),
                )
                .tab(unnamed_tab("Test").field(text("localizedTitle").localized())),
        )
        .field(
            group("meta")
                .field(text("title"))
                .field(textarea("description"))
                .field(upload("image", "media")),
        )
        .versions(false)
}

// Not ported yet: live-preview/collections/Posts.ts:22
//
// (doc) => `/live-preview/posts/${doc?.slug}`
fn posts_preview(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented(
        "live-preview/collections/Posts.ts:22",
    ))
}

// Not ported yet: live-preview/collections/Posts.ts:66
//
// ({ id }) => {
//   return {
//     id: {
//       not_in: [id],
//     },
//   }
// }
fn related_posts_filter_options(_: FilterOptionsArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "live-preview/collections/Posts.ts:66",
    ))
}
