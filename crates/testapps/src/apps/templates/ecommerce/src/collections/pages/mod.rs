pub mod hooks;

use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, Component, Drafts, Error, Field, FieldAdmin,
    FieldComponents, FieldHookArgs, Function, LivePreview, Position, PreviewUrl, Result, UrlArgs,
    Value, blocks, date, document,
    js::{Js, Prop},
    now_iso, slug, tab, tabs, text, textarea, ui, unnamed_tab, upload,
};

use crate::apps::templates::ecommerce::src::{
    access::{admin_only, admin_or_published_status},
    blocks::{
        archive_block::config as archive_block_config, banner::config as banner_config,
        call_to_action::config, carousel::config as carousel_config,
        content::config as content_config, form::config as form_config,
        media_block::config as media_block_config,
        three_item_grid::config as three_item_grid_config,
    },
    collections::pages::hooks::revalidate_page,
    fields::hero,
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
        .frontend_url(pages_frontend_url)
        .create_access(admin_only::admin_only)
        .delete_access(admin_only::admin_only)
        .read_access(admin_or_published_status::admin_or_published_status)
        .update_access(admin_only::admin_only)
        .admin(
            CollectionAdmin::new()
                .group("Content")
                .default_columns(["title", "slug", "updatedAt"])
                .live_preview(
                    LivePreview::new().url(PreviewUrl::Function(Function::new(pages_url))),
                )
                .preview(pages_preview)
                .use_as_title("title"),
        )
        .field(text("title").required())
        .field(
            date("publishedOn")
                .admin(
                    FieldAdmin::new()
                        .date(document! { "pickerAppearance": "dayAndTime" })
                        .position(Position::Sidebar),
                )
                .before_change(published_on_before_change),
        )
        .field(
            tabs()
                .tab(unnamed_tab("Hero").field(hero::hero()))
                .tab(
                    unnamed_tab("Content").field(
                        blocks("layout")
                            .block(config::call_to_action())
                            .block(content_config::content())
                            .block(media_block_config::media_block())
                            .block(archive_block_config::archive())
                            .block(carousel_config::carousel())
                            .block(three_item_grid_config::three_item_grid())
                            .block(banner_config::banner())
                            .block(form_config::form_block())
                            .required(),
                    ),
                )
                .tab(meta()),
        )
        .field(slug("slug").use_as_slug("title"))
        .after_change(revalidate_page::revalidate_page)
        .after_delete(revalidate_page::revalidate_delete)
        .versions(
            CollectionVersions::new()
                .drafts(Drafts::new().autosave(true))
                .max_per_doc(50),
        )
}

// Not ported yet: src/collections/Pages/index.ts:26
//
// ({ doc }) => {
//   if (!doc.slug) return null
//
//   return doc.slug === 'home' ? '/' : `/${encodeURIComponent(doc.slug)}`
// }
fn pages_frontend_url(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented("src/collections/Pages/index.ts:26"))
}

// Not ported yet: src/collections/Pages/index.ts:41
//
// ({ data, req }) =>
// generatePreviewPath({
//   slug: data?.slug,
//   collection: 'pages',
//   req,
// })
fn pages_url(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented("src/collections/Pages/index.ts:41"))
}

// Not ported yet: src/collections/Pages/index.ts:48
//
// (data, { req }) =>
// generatePreviewPath({
//   slug: data?.slug as string,
//   collection: 'pages',
//   req,
// })
fn pages_preview(_: UrlArgs) -> Result<Option<String>> {
    Err(Error::not_implemented("src/collections/Pages/index.ts:48"))
}

fn published_on_before_change(args: FieldHookArgs) -> Option<Value> {
    if args.sibling_data.prop("_status").is("published") && !args.value.is_truthy() {
        return Some(Value::from(now_iso()));
    }
    args.value
}
