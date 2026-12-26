use std::env;

use cargohold::{
    Access, Collection, ConditionArgs, Document, Field, FieldAdmin, FilterOptions,
    FilterOptionsArgs, Function, LivePreview, Position, PreviewUrl, UrlArgs, Value, array, blocks,
    document, field,
    js::{Js, Prop, encode_uri_component, search_params},
    plugins::seo::{
        meta_description_field, meta_image_field, meta_title_field, overview_field, preview_field,
    },
    relationship, rich_text,
    richtext::{
        FeaturesArgs, fixed_toolbar_feature, heading_feature, horizontal_rule_feature,
        inline_toolbar_feature, lexical,
    },
    slug, tab, tabs, text, unnamed_tab, upload,
};

use crate::apps::templates::ecommerce::src::blocks::{
    call_to_action::config::call_to_action, content::config::content,
    media_block::config::media_block,
};

pub fn products_collection(mut collection: Collection) -> Collection {
    let admin = &mut collection.admin;
    admin.default_columns = ["title", "enableVariants", "_status", "variants.variants"]
        .map(String::from)
        .into();
    admin.live_preview =
        Some(LivePreview::new().url(PreviewUrl::Function(Function::new(preview_path))));
    admin.preview = Some(Function::new(preview_path));
    admin.use_as_title = Some("title".into());
    let default_populate = document! {
        "title": true,
        "slug": true,
        "variantOptions": true,
        "variants": true,
        "enableVariants": true,
        "gallery": true,
        "priceInUSD": true,
        "inventory": true,
        "meta": true,
    };
    let default_fields = std::mem::take(&mut collection.fields);
    collection
        .default_populate(default_populate)
        .frontend_url(|args: UrlArgs| {
            let slug = args.data.prop("slug").filter(|slug| slug.is_truthy())?;
            Some(format!("/products/{}", encode_uri_component(slug)))
        })
        .field(text("title").required())
        .field(
            tabs()
                .tab(
                    unnamed_tab("Content")
                        .field(description())
                        .field(gallery())
                        .field(
                            blocks("layout")
                                .block(call_to_action())
                                .block(content())
                                .block(media_block()),
                        ),
                )
                .tab(
                    unnamed_tab("Product Details").fields(default_fields).field(
                        relationship("relatedProducts", "products")
                            .filter_options(FilterOptions::function(other_products))
                            .has_many(true),
                    ),
                )
                .tab(meta()),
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

fn description() -> Field {
    let editor = lexical().features_with(|args: FeaturesArgs| {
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
    });
    rich_text("description")
        .editor(editor)
        .without_label()
        .into()
}

fn gallery() -> Field {
    let has_variants = |args: ConditionArgs| {
        args.data.prop("enableVariants").is(true)
            && args.data.prop("variantTypes").length().is_above(0)
    };
    array("gallery")
        .min_rows(1)
        .field(upload("image", "media").required())
        .field(
            relationship("variantOption", "variantOptions")
                .admin(FieldAdmin::new().condition(has_variants))
                .filter_options(FilterOptions::function(options_of_product)),
        )
        .into()
}

fn options_of_product(args: FilterOptionsArgs) -> Access {
    let types = args.data.prop("variantTypes");
    let types = types
        .list()
        .filter(|_| args.data.prop("enableVariants").is_truthy());
    let id_of = |item: &Value| match item.prop("id") {
        Some(id) if id.is_truthy() => id.clone(),
        _ => item.clone(),
    };
    let types: Vec<Value> = types.into_iter().flatten().map(id_of).collect();
    field("variantType").is_in(types).into()
}

fn other_products(args: FilterOptionsArgs) -> Access {
    match args.id {
        Some(id) => field("id").not_in([id]).into(),
        None => field("id").exists(true).into(),
    }
}

fn meta() -> Field {
    let title_and_description = document! {
        "titlePath": "meta.title",
        "descriptionPath": "meta.description",
    };
    let mut overview = title_and_description.clone();
    overview.insert("imagePath".into(), "meta.image".into());
    tab("meta")
        .label("SEO")
        .field(overview_field(overview))
        .field(meta_title_field(true))
        .field(meta_image_field("media", false))
        .field(meta_description_field(false))
        .field(preview_field(title_and_description))
        .into()
}

fn preview_path(args: UrlArgs) -> Option<String> {
    let slug = args.data.prop("slug").filter(|slug| !slug.is_null())?;
    let path = format!("/products/{}", encode_uri_component(slug));
    let secret = env::var("PREVIEW_SECRET").unwrap_or_default();
    let params: Document = document! { "path": path, "previewSecret": secret };
    Some(format!("/next/preview?{}", search_params(params)))
}
