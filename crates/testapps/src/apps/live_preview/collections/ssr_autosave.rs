use cargohold::{
    Autosave, Collection, CollectionAdmin, CollectionVersions, Drafts, Error, FieldAdmin, Labels,
    Position, Result, UrlArgs, blocks, group, relationship, tabs, text, textarea, unnamed_tab,
    upload,
};

use crate::apps::live_preview::{
    blocks::{archive_block, call_to_action, content, media_block},
    fields::hero,
};

pub fn ssr_autosave() -> Collection {
    Collection::new("ssr-autosave")
        .labels(Labels::new("SSR Autosave Page", "SSR Autosave Pages"))
        .read_access(|_| true)
        .create_access(|_| true)
        .update_access(|_| true)
        .delete_access(|_| true)
        .versions(
            CollectionVersions::new().drafts(Drafts::new().autosave(Autosave {
                interval: Some(375),
                ..Autosave::default()
            })),
        )
        .admin(
            CollectionAdmin::new()
                .description(
                    "This collections has drafts and autosave enabled. Changes will \
        automatically trigger a full router refresh, which fetches draft \
        content on the server.",
                )
                .use_as_title("title")
                .default_columns(["id", "title", "slug", "createdAt"])
                .preview(ssr_autosave_preview),
        )
        .field(
            text("slug")
                .required()
                .unique()
                .admin(FieldAdmin::new().position(Position::Sidebar)),
        )
        .field(
            relationship("tenant", "tenants").admin(FieldAdmin::new().position(Position::Sidebar)),
        )
        .field(text("title").required())
        .field(
            tabs().tab(unnamed_tab("Hero").field(hero::hero())).tab(
                unnamed_tab("Content").field(
                    blocks("layout")
                        .block(call_to_action::call_to_action())
                        .block(content::content())
                        .block(media_block::media_block())
                        .block(archive_block::archive()),
                ),
            ),
        )
        .field(
            group("meta")
                .field(text("title"))
                .field(textarea("description"))
                .field(upload("image", "media")),
        )
}

// Not ported yet: live-preview/collections/SSRAutosave.ts:34
//
// (doc) => `/live-preview/ssr-autosave/${doc?.slug}`
fn ssr_autosave_preview(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented(
        "live-preview/collections/SSRAutosave.ts:34",
    ))
}
