use cargohold::{
    Config, Localization, TypescriptConfig,
    js::{Js, Prop},
    plugins::nested_docs::{BreadcrumbArgs, NestedDocsOptions, nested_docs_plugin},
};

use crate::apps::plugin_nested_docs::collections::{categories, pages, users};

fn url(args: &BreadcrumbArgs, name: &str) -> String {
    let parts = args.docs.iter().map(|doc| doc.prop(name).to_text());
    parts.map(|part| format!("/{part}")).collect()
}

pub fn config(config: Config) -> Config {
    config
        .collection(pages::pages())
        .collection(categories::categories())
        .collection(users::users())
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .plugin(nested_docs_plugin(
            NestedDocsOptions::new()
                .collections(["pages"])
                .generate_label(|args| args.doc.prop("title").to_text())
                .generate_url(|args| url(&args, "slug")),
        ))
        .plugin(nested_docs_plugin(
            NestedDocsOptions::new()
                .breadcrumbs_field_slug("categorization")
                .collections(["categories"])
                .generate_label(|args| args.doc.prop("name").to_text())
                .generate_url(|args| url(&args, "name"))
                .parent_field_slug("owner"),
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
