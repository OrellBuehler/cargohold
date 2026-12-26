use cargohold::{
    Access, Collection, ConditionArgs, Document, FieldAdmin, FilterOptions, FilterOptionsArgs,
    Function, LivePreview, Position, PreviewUrl, Select, UrlArgs, Value, array, blocks, document,
    field,
    js::{Assign, Js, Prop, encode_uri_component},
    json,
    plugins::seo::{
        meta_description_field, meta_image_field, meta_title_field, overview_field, preview_field,
    },
    relationship, rich_text,
    richtext::{
        fixed_toolbar_feature, heading_feature, horizontal_rule_feature, inline_toolbar_feature,
        lexical,
    },
    slug, tab, tabs, text, unnamed_tab, upload,
};

use crate::apps::templates::ecommerce::{
    blocks::{
        call_to_action::config, content::config as content_config,
        media_block::config as media_block_config,
    },
    utilities::generate_preview_path,
};

pub fn products_collection(mut collection: Collection) -> Collection {
    collection.admin = collection
        .admin
        .default_columns(["title", "enableVariants", "_status", "variants.variants"])
        .live_preview(LivePreview::new().url(PreviewUrl::Function(Function::new(
            |args: UrlArgs| {
                generate_preview_path::generate_preview_path(
                    Some(&Value::from("products")),
                    args.data.prop("slug"),
                )
                .string()
            },
        ))))
        .preview(|args: UrlArgs| {
            generate_preview_path::generate_preview_path(
                Some(&Value::from("products")),
                args.data.prop("slug"),
            )
            .string()
        })
        .use_as_title("title");
    let default_fields = std::mem::take(&mut collection.fields);
    collection
        .frontend_url(|args: UrlArgs| {
            if args.data.prop("slug").is_truthy() {
                Some(format!(
                    "/products/{}",
                    encode_uri_component(args.data.prop("slug"))
                ))
            } else {
                None
            }
        })
        .default_populate(Select(document! {
            "title": true,
            "slug": true,
            "variantOptions": true,
            "variants": true,
            "enableVariants": true,
            "gallery": true,
            "priceInUSD": true,
            "inventory": true,
            "meta": true,
        }))
        .field(text("title").required())
        .field(
            tabs()
                .tab(
                    unnamed_tab("Content")
                        .field(
                            rich_text("description")
                                .editor(lexical().features_with(|args| {
                                    let mut features = args.root_features;
                                    features.extend([
                                        heading_feature()
                                            .enabled_heading_sizes(["h1", "h2", "h3", "h4"])
                                            .into(),
                                        fixed_toolbar_feature().into(),
                                        inline_toolbar_feature(),
                                        horizontal_rule_feature(),
                                    ]);
                                    features
                                }))
                                .without_label(),
                        )
                        .field(
                            array("gallery")
                                .min_rows(1)
                                .field(upload("image", "media").required())
                                .field(
                                    relationship("variantOption", "variantOptions")
                                        .admin(FieldAdmin::new().condition(
                                            |args: ConditionArgs| {
                                                args.data.prop("enableVariants").is(true)
                                                    && args
                                                        .data
                                                        .prop("variantTypes")
                                                        .length()
                                                        .to_number()
                                                        > 0.0
                                            },
                                        ))
                                        .filter_options(FilterOptions::function(
                                            variant_option_filter_options,
                                        )),
                                ),
                        )
                        .field(
                            blocks("layout")
                                .block(config::call_to_action())
                                .block(content_config::content())
                                .block(media_block_config::media_block()),
                        ),
                )
                .tab(
                    unnamed_tab("Product Details").fields(default_fields).field(
                        relationship("relatedProducts", "products")
                            .filter_options(FilterOptions::function(
                                related_products_filter_options,
                            ))
                            .has_many(true),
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
        .field(
            relationship("categories", "categories")
                .admin(
                    FieldAdmin::new()
                        .position(Position::Sidebar)
                        .sort_options("title"),
                )
                .has_many(true),
        )
        .field(slug("slug").use_as_slug("title"))
}

fn variant_option_filter_options(args: FilterOptionsArgs) -> Access {
    if args.data.prop("enableVariants").is_truthy()
        && args.data.prop("variantTypes").length().is_truthy()
    {
        let variant_type_ids = {
            let mut items = Vec::new();
            for item in args.data.prop("variantTypes").list().into_iter().flatten() {
                if item.type_of() == "object" && item.prop("id").is_truthy() {
                    items.push(item.prop("id").cloned().unwrap_or_default());
                    continue;
                }
                items.push(item.to_json().unwrap_or_default());
            }
            Value::Array(items)
        };
        if variant_type_ids.length().is(0) {
            return Access::Where(field("variantType").is_in(json!([])));
        }
        let query =
            Document::new().with("variantType", Document::new().with("in", &variant_type_ids));
        return Access::Where(query.into());
    }
    Access::Where(field("variantType").is_in(json!([])))
}

fn related_products_filter_options(args: FilterOptionsArgs) -> Access {
    if args.id.is_truthy() {
        return Access::Where(field("id").not_in(json!([args.id.to_json()])));
    }
    Access::Where(field("id").exists(true))
}
