use cargohold::{
    Collection, CollectionAdmin, Error, FieldAdmin, Labels, Position, Result, UrlArgs, blocks,
    document, group, relationship, tabs, text, textarea, unnamed_tab, upload,
};

use crate::apps::live_preview::{
    blocks::{archive_block, call_to_action, content, media_block},
    fields::hero,
};

pub fn custom_live_preview() -> Collection {
    Collection::new("custom-live-preview")
        .labels(Labels::new(
            "Custom Live Preview Page",
            "Custom Live Preview Pages",
        ))
        .read_access(|_| true)
        .create_access(|_| true)
        .update_access(|_| true)
        .delete_access(|_| true)
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .default_columns(["id", "title", "slug", "createdAt"])
                .preview(custom_live_preview_preview)
                .components(document! {
                    "views": {
                        "edit": {
                            "livePreview": {
                                "Component": "/components/CustomLivePreview.js#CustomLivePreview",
                            },
                        },
                    },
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
        .versions(false)
}

// Not ported yet: live-preview/collections/CustomLivePreview.ts:25
//
// (doc) => `/live-preview/ssr/${doc?.slug}`
fn custom_live_preview_preview(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented(
        "live-preview/collections/CustomLivePreview.ts:25",
    ))
}
