pub mod hooks;

use cargohold::{
    Autosave, Collection, CollectionAdmin, CollectionVersions, Drafts, Field, FieldAdmin, Function,
    LivePreview, Position, PreviewUrl, Select, UrlArgs, Value, blocks, date, document,
    js::{Assign, Js, Prop, encode_uri_component},
    plugins::seo::{
        meta_description_field, meta_image_field, meta_title_field, overview_field, preview_field,
    },
    slug, tab, tabs, text, unnamed_tab,
};

use crate::apps::templates::website::{
    access::{authenticated, authenticated_or_published},
    blocks::{
        archive_block::config as archive_block_config,
        call_to_action::config as call_to_action_config, content::config as content_config,
        form::config as form_config, media_block::config as media_block_config,
    },
    collections::pages::hooks::revalidate_page,
    heros::config,
    hooks::populate_published_at,
    utilities::generate_preview_path,
};

fn meta() -> Field {
    let title_and_description = document! {
        "titlePath": "meta.title",
        "descriptionPath": "meta.description",
    };
    let overview = title_and_description
        .clone()
        .with("imagePath", "meta.image");
    tab("meta")
        .label("SEO")
        .field(overview_field(overview))
        .field(meta_title_field(true))
        .field(meta_image_field("media", false))
        .field(meta_description_field(false))
        .field(preview_field(title_and_description))
        .into()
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
