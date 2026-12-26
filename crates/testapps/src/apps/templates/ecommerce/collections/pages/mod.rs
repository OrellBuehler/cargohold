pub mod hooks;

use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, Drafts, FieldAdmin, FieldHookArgs, Function,
    LivePreview, Position, PreviewUrl, UrlArgs, Value, blocks, date, document,
    js::{Js, Prop, encode_uri_component},
    now_iso,
    plugins::seo::{
        meta_description_field, meta_image_field, meta_title_field, overview_field, preview_field,
    },
    slug, tab, tabs, text, unnamed_tab,
};

use crate::apps::templates::ecommerce::{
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
    utilities::generate_preview_path,
};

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
                .live_preview(LivePreview::new().url(PreviewUrl::Function(Function::new(
                    |args: UrlArgs| {
                        generate_preview_path::generate_preview_path(
                            Some(&Value::from("pages")),
                            args.data.prop("slug"),
                        )
                        .string()
                    },
                ))))
                .preview(|args: UrlArgs| {
                    generate_preview_path::generate_preview_path(
                        Some(&Value::from("pages")),
                        args.data.prop("slug"),
                    )
                    .string()
                })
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
                .tab(
                    tab("meta")
                        .label("SEO")
                        .field(overview_field(document! {
                            "titlePath": "meta.title",
                            "descriptionPath": "meta.description",
                            "imagePath": "meta.image",
                        }))
                        .field(meta_title_field(true))
                        .field(meta_image_field("media", false))
                        .field(meta_description_field(false))
                        .field(preview_field(document! {
                            "titlePath": "meta.title",
                            "descriptionPath": "meta.description",
                        })),
                ),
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

fn pages_frontend_url(args: UrlArgs) -> Option<String> {
    if !args.data.prop("slug").is_truthy() {
        return None;
    }
    if args.data.prop("slug").is("home") {
        Some("/".into())
    } else {
        Some(format!("/{}", encode_uri_component(args.data.prop("slug"))))
    }
}

fn published_on_before_change(args: FieldHookArgs) -> Option<Value> {
    if args.sibling_data.prop("_status").is("published") && !args.value.is_truthy() {
        return Some(Value::from(now_iso()));
    }
    args.value
}
