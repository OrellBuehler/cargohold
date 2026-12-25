pub mod hooks;

use cargohold::{
    Autosave, Collection, CollectionAdmin, CollectionVersions, Component, Drafts, Error, Field,
    FieldAdmin, FieldComponents, Function, LivePreview, Position, PreviewUrl, Result, Select,
    UrlArgs, blocks, date, document, slug, tab, tabs, text, textarea, ui, unnamed_tab, upload,
};

use crate::apps::templates::website::src::{
    access::{authenticated, authenticated_or_published},
    blocks::{
        archive_block::config as archive_block_config,
        call_to_action::config as call_to_action_config, content::config as content_config,
        form::config as form_config, media_block::config as media_block_config,
    },
    collections::pages::hooks::revalidate_page,
    heros::config,
    hooks::populate_published_at,
};

fn meta() -> Field {
    tab("meta")
.label("SEO")
.field(ui("overview")
.admin(FieldAdmin::new()
.components(FieldComponents { field: Some(Component::with_props("@payloadcms/plugin-seo/client#OverviewComponent", document! {
    "descriptionPath": "meta.description",
    "imagePath": "meta.image",
    "titlePath": "meta.title",
})), ..FieldComponents::default() }))

.label("Overview"))
.field(text("title")
.admin(FieldAdmin::new()
.components(FieldComponents { field: Some(Component::with_props("@payloadcms/plugin-seo/client#MetaTitleComponent", document! { "hasGenerateTitleFn": true })), ..FieldComponents::default() }))
.localized())
.field(upload("image", "media")
.admin(FieldAdmin::new()
.components(FieldComponents { field: Some(Component::with_props("@payloadcms/plugin-seo/client#MetaImageComponent", document! { "hasGenerateImageFn": false })), ..FieldComponents::default() })
.description("Maximum upload file size: 12MB. Recommended file size for images \
        is <500KB."))
.label("Meta Image")
.localized())
.field(textarea("description")
.admin(FieldAdmin::new()
.components(FieldComponents { field: Some(Component::with_props("@payloadcms/plugin-seo/client#MetaDescriptionComponent", document! { "hasGenerateDescriptionFn": false })), ..FieldComponents::default() }))
.localized())
.field(ui("preview")
.admin(FieldAdmin::new()
.components(FieldComponents { field: Some(Component::with_props("@payloadcms/plugin-seo/client#PreviewComponent", document! { "descriptionPath": "meta.description", "titlePath": "meta.title" })), ..FieldComponents::default() }))
.label("Preview")).into()
}

pub fn pages() -> Collection {
    Collection::new("pages")
        .create_access(authenticated::authenticated)
        .delete_access(authenticated::authenticated)
        .read_access(authenticated_or_published::authenticated_or_published)
        .update_access(authenticated::authenticated)
        .default_populate(Select(document! { "title": true, "slug": true }))
        .frontend_url(pages_frontend_url)
        .admin(
            CollectionAdmin::new()
                .default_columns(["title", "slug", "updatedAt"])
                .live_preview(
                    LivePreview::new().url(PreviewUrl::Function(Function::new(pages_url))),
                )
                .preview(pages_preview)
                .use_as_title("title"),
        )
        .field(text("title").required())
        .field(
            tabs()
                .tab(unnamed_tab("Hero").field(config::hero()))
                .tab(
                    unnamed_tab("Content").field(
                        blocks("layout")
                            .block(call_to_action_config::call_to_action())
                            .block(content_config::content())
                            .block(media_block_config::media_block())
                            .block(archive_block_config::archive())
                            .block(form_config::form_block())
                            .required()
                            .admin(FieldAdmin::new().init_collapsed(true)),
                    ),
                )
                .tab(meta()),
        )
        .field(date("publishedAt").admin(FieldAdmin::new().position(Position::Sidebar)))
        .field(slug("slug").use_as_slug("title"))
        .after_change(revalidate_page::revalidate_page)
        .before_change(populate_published_at::populate_published_at)
        .after_delete(revalidate_page::revalidate_delete)
        .versions(
            CollectionVersions::new()
                .drafts(
                    Drafts::new()
                        .autosave(Autosave {
                            interval: Some(100),
                            ..Autosave::default()
                        })
                        .schedule_publish(true),
                )
                .max_per_doc(50),
        )
}

// Not ported yet: src/collections/Pages/index.ts:41
//
// ({ doc }) => {
//   if (!doc.slug) return null
//
//   return doc.slug === 'home' ? '/' : `/${encodeURIComponent(doc.slug)}`
// }
fn pages_frontend_url(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented("src/collections/Pages/index.ts:41"))
}

// Not ported yet: src/collections/Pages/index.ts:49
//
// ({ data, req }) =>
// generatePreviewPath({
//   slug: data?.slug,
//   collection: 'pages',
//   req,
// })
fn pages_url(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented("src/collections/Pages/index.ts:49"))
}

// Not ported yet: src/collections/Pages/index.ts:56
//
// (data, { req }) =>
// generatePreviewPath({
//   slug: data?.slug as string,
//   collection: 'pages',
//   req,
// })
fn pages_preview(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented("src/collections/Pages/index.ts:56"))
}
