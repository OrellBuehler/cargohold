use cargohold::{
    Config, Localization, TypescriptConfig,
    js::{Js, Prop},
    plugins::nested_docs::{BreadcrumbArgs, NestedDocsOptions, nested_docs_plugin},
};

use crate::apps::plugin_nested_docs::collections::{categories, pages, users};

fn generate_url(args: BreadcrumbArgs) -> String {
    let mut url = String::new();
    for doc in &args.docs {
        url = format!("{}/{}", url, doc.prop("slug").to_text());
    }
    url
}

fn generate_url_2(args: BreadcrumbArgs) -> String {
    let mut url = String::new();
    for doc in &args.docs {
        url = format!("{}/{}", url, doc.prop("name").to_text());
    }
    url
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
                .generate_label(|args: BreadcrumbArgs| args.doc.prop("title").to_text())
                .generate_url(generate_url),
        ))
        .plugin(nested_docs_plugin(
            NestedDocsOptions::new()
                .breadcrumbs_field_slug("categorization")
                .collections(["categories"])
                .generate_label(|args: BreadcrumbArgs| args.doc.prop("name").to_text())
                .generate_url(generate_url_2)
                .parent_field_slug("owner"),
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
