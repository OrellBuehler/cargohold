use cargohold::{
    Access, Collection, CollectionAdmin, FieldAdmin, FilterOptions, FilterOptionsArgs, Position,
    UrlArgs, blocks, field, group,
    js::{Js, Prop},
    json, relationship, tabs, text, textarea, unnamed_tab, upload,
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
                .preview(|args: UrlArgs| {
                    Some(format!(
                        "/live-preview/posts/{}",
                        args.data.prop("slug").to_text()
                    ))
                }),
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
                                    |args: FilterOptionsArgs| {
                                        Access::Where(
                                            field("id").not_in(json!([args.id.to_json()])),
                                        )
                                    },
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
