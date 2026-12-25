pub mod hooks;

use std::env;

use cargohold::{
    Access, Autosave, Collection, CollectionAdmin, CollectionVersions, Component, Document, Drafts,
    Field, FieldAdmin, FieldComponents, FieldHookArgs, FilterOptions, FilterOptionsArgs, Function,
    LivePreview, Position, PreviewUrl, Select, UrlArgs, Value, array, date, document, field,
    js::{Assign, Js, Prop, encode_uri_component, search_params},
    json, now_iso, relationship, rich_text,
    richtext::{
        blocks_feature, fixed_toolbar_feature, heading_feature, horizontal_rule_feature,
        inline_toolbar_feature, lexical,
    },
    slug, tab, tabs, text, textarea, ui, unnamed_tab, upload,
};

use crate::apps::templates::website::src::{
    access::{authenticated, authenticated_or_published},
    blocks::{
        banner::config, code::config as code_config, media_block::config as media_block_config,
    },
    collections::posts::hooks::{populate_authors, revalidate_post},
};

fn meta() -> Field {
    tab("meta")
        .label("SEO")
        .field(
            ui("overview")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some(Component::with_props(
                        "@payloadcms/plugin-seo/client#OverviewComponent",
                        document! {
                            "descriptionPath": "meta.description",
                            "imagePath": "meta.image",
                            "titlePath": "meta.title",
                        },
                    )),
                    ..FieldComponents::default()
                }))
                .label("Overview"),
        )
        .field(
            text("title")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some(Component::with_props(
                        "@payloadcms/plugin-seo/client#MetaTitleComponent",
                        document! { "hasGenerateTitleFn": true },
                    )),
                    ..FieldComponents::default()
                }))
                .localized(),
        )
        .field(
            upload("image", "media")
                .admin(
                    FieldAdmin::new()
                        .components(FieldComponents {
                            field: Some(Component::with_props(
                                "@payloadcms/plugin-seo/client#MetaImageComponent",
                                document! { "hasGenerateImageFn": false },
                            )),
                            ..FieldComponents::default()
                        })
                        .description(
                            "Maximum upload file size: 12MB. Recommended file size for images \
        is <500KB.",
                        ),
                )
                .label("Meta Image")
                .localized(),
        )
        .field(
            textarea("description")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some(Component::with_props(
                        "@payloadcms/plugin-seo/client#MetaDescriptionComponent",
                        document! { "hasGenerateDescriptionFn": false },
                    )),
                    ..FieldComponents::default()
                }))
                .localized(),
        )
        .field(
            ui("preview")
                .admin(FieldAdmin::new().components(FieldComponents {
                    field: Some(Component::with_props(
                        "@payloadcms/plugin-seo/client#PreviewComponent",
                        document! { "descriptionPath": "meta.description", "titlePath": "meta.title" },
                    )),
                    ..FieldComponents::default()
                }))
                .label("Preview"),
        )
        .into()
}

pub fn posts() -> Collection {
    Collection::new("posts")
        .create_access(authenticated::authenticated)
        .delete_access(authenticated::authenticated)
        .read_access(authenticated_or_published::authenticated_or_published)
        .update_access(authenticated::authenticated)
        .default_populate(Select(document! {
            "title": true,
            "slug": true,
            "categories": true,
            "meta": { "image": true, "description": true },
        }))
        .frontend_url(|args: UrlArgs| {
            if args.data.prop("slug").is_truthy() {
                Some(format!(
                    "/posts/{}",
                    encode_uri_component(args.data.prop("slug"))
                ))
            } else {
                None
            }
        })
        .admin(
            CollectionAdmin::new()
                .default_columns(["title", "slug", "updatedAt"])
                .live_preview(
                    LivePreview::new().url(PreviewUrl::Function(Function::new(posts_url))),
                )
                .preview(posts_preview)
                .use_as_title("title"),
        )
        .field(text("title").required())
        .field(
            tabs()
                .tab(
                    unnamed_tab("Content")
                        .field(upload("heroImage", "media"))
                        .field(
                            rich_text("content")
                                .editor(lexical().features_with(|args| {
                                    let mut features = args.root_features;
                                    features.extend([
                                        heading_feature()
                                            .enabled_heading_sizes(["h1", "h2", "h3", "h4"])
                                            .into(),
                                        blocks_feature()
                                            .block(config::banner())
                                            .block(code_config::code_block())
                                            .block(media_block_config::media_block())
                                            .into(),
                                        fixed_toolbar_feature().into(),
                                        inline_toolbar_feature(),
                                        horizontal_rule_feature(),
                                    ]);
                                    features
                                }))
                                .without_label()
                                .required(),
                        ),
                )
                .tab(
                    unnamed_tab("Meta")
                        .field(
                            relationship("relatedPosts", "posts")
                                .admin(FieldAdmin::new().position(Position::Sidebar))
                                .filter_options(FilterOptions::function(
                                    |args: FilterOptionsArgs| {
                                        Access::Where(
                                            field("id").not_in(json!([args.id.to_json()])),
                                        )
                                    },
                                ))
                                .has_many(true),
                        )
                        .field(
                            relationship("categories", "categories")
                                .admin(FieldAdmin::new().position(Position::Sidebar))
                                .has_many(true),
                        ),
                )
                .tab(meta()),
        )
        .field(
            date("publishedAt")
                .admin(
                    FieldAdmin::new()
                        .date(document! { "pickerAppearance": "dayAndTime" })
                        .position(Position::Sidebar),
                )
                .before_change(published_at_before_change),
        )
        .field(
            relationship("authors", "users")
                .admin(FieldAdmin::new().position(Position::Sidebar))
                .has_many(true),
        )
        .field(
            array("populatedAuthors")
                .update_access(|_| false)
                .admin(FieldAdmin::new().disabled(true).read_only(true))
                .field(text("id"))
                .field(text("name")),
        )
        .field(slug("slug").use_as_slug("title"))
        .after_change(revalidate_post::revalidate_post)
        .after_read(populate_authors::populate_authors)
        .after_delete(revalidate_post::revalidate_delete)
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

fn posts_url(args: UrlArgs) -> Option<String> {
    if args.data.prop("slug").is_undefined() || args.data.prop("slug").is_null() {
        return None;
    }
    let encoded_slug = encode_uri_component(args.data.prop("slug"));
    let encoded_params = search_params(
        Document::new()
            .with("path", format!("/posts/{}", encoded_slug))
            .with(
                "previewSecret",
                env::var("PREVIEW_SECRET").ok().truthy_or(""),
            ),
    );
    let url = format!("/next/preview?{}", encoded_params);
    Some(url.to_string())
}

fn posts_preview(args: UrlArgs) -> Option<String> {
    if args.data.prop("slug").is_undefined() || args.data.prop("slug").is_null() {
        return None;
    }
    let encoded_slug = encode_uri_component(args.data.prop("slug"));
    let encoded_params = search_params(
        Document::new()
            .with("path", format!("/posts/{}", encoded_slug))
            .with(
                "previewSecret",
                env::var("PREVIEW_SECRET").ok().truthy_or(""),
            ),
    );
    let url = format!("/next/preview?{}", encoded_params);
    Some(url.to_string())
}

fn published_at_before_change(args: FieldHookArgs) -> Option<Value> {
    if args.sibling_data.prop("_status").is("published") && !args.value.is_truthy() {
        return Some(Value::from(now_iso()));
    }
    args.value
}
