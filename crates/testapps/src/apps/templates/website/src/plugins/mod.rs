use cargohold::{
    Collection, FieldAdmin, FieldKind, Plugin,
    js::{Js, Prop},
    plugins::{
        form_builder::{FormBuilderOptions, form_builder_plugin},
        nested_docs::{BreadcrumbArgs, NestedDocsOptions, nested_docs_plugin},
        redirects::{RedirectsOptions, redirects_plugin},
        search::{SearchOptions, search_plugin},
        seo::{GenerateArgs, SeoOptions, seo_plugin},
    },
    richtext::{FeaturesArgs, fixed_toolbar_feature, heading_feature, lexical},
};

use crate::apps::templates::website::src::{
    hooks::revalidate_redirects::revalidate_redirects,
    search::{before_sync::before_sync_with_search, field_overrides::with_search_fields},
};

fn generate_title(args: GenerateArgs) -> String {
    let title = args.doc.prop("title");
    if title.is_truthy() {
        format!("{} | Payload Website Template", title.to_text())
    } else {
        "Payload Website Template".to_string()
    }
}

fn generate_url(args: BreadcrumbArgs) -> String {
    let slugs = args.docs.iter().map(|doc| doc.prop("slug").to_text());
    slugs.map(|slug| format!("/{slug}")).collect()
}

fn redirect_overrides(mut collection: Collection) -> Collection {
    for field in &mut collection.fields {
        if field.name() == Some("from") {
            field.base.admin = FieldAdmin::new()
                .description("You will need to rebuild the website when changing this field.");
        }
    }
    collection.after_change(revalidate_redirects)
}

fn form_overrides(mut collection: Collection) -> Collection {
    for field in &mut collection.fields {
        if field.name() == Some("confirmationMessage") {
            let editor = lexical().features_with(|args: FeaturesArgs| {
                let mut features = args.root_features;
                features.push(fixed_toolbar_feature().into());
                features.push(
                    heading_feature()
                        .enabled_heading_sizes(["h1", "h2", "h3", "h4"])
                        .into(),
                );
                features
            });
            if let FieldKind::RichText(rich_text) = &mut field.kind {
                rich_text.editor = Some(editor.into());
            }
        }
    }
    collection
}

pub fn plugins() -> [Plugin; 5] {
    [
        redirects_plugin(
            RedirectsOptions::new()
                .collections(["pages", "posts"])
                .overrides(redirect_overrides),
        ),
        nested_docs_plugin(
            NestedDocsOptions::new()
                .collections(["categories"])
                .generate_url(generate_url),
        ),
        seo_plugin(SeoOptions::new().generate_title(generate_title)),
        form_builder_plugin(
            FormBuilderOptions::new()
                .field("payment", false)
                .form_overrides(form_overrides),
        ),
        search_plugin(
            SearchOptions::new()
                .collections(["posts"])
                .before_sync(before_sync_with_search)
                .search_overrides(with_search_fields),
        ),
    ]
}
