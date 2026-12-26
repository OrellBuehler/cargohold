use cargohold::{
    Config, Field, FindById, I18nOptions, LocalApi, Localization, Result, TypescriptConfig,
    document,
    js::{Js, Prop},
    languages,
    plugins::seo::{GenerateArgs, SeoOptions, seo_plugin},
    text,
};

use crate::apps::plugin_seo::{
    collections::{media, pages, pages_with_imported_fields, users},
    globals::site_settings,
};

async fn generate_title(args: GenerateArgs) -> Result<String> {
    let title = args.doc.prop("title");
    if args.doc.prop("id").is_truthy() {
        let find = FindById::new("pages", args.doc.prop("id").to_id())
            .disable_errors(true)
            .override_access(true)
            .trash(true);
        let stored_page = args.req.cms.find_by_id(find).await?;
        let title = stored_page.prop("title").truthy_or(title);
        return Ok(format!("Website.com — {}", title.to_text()));
    }
    Ok(format!("Website.com — {}", title.to_text()))
}

fn generate_description(args: GenerateArgs) -> String {
    let excerpt = args.doc.prop("excerpt");
    excerpt.truthy_or("generated description").to_text()
}

fn fields(mut fields: Vec<Field>) -> Vec<Field> {
    for field in &mut fields {
        if field.name() == Some("title") {
            let components = &mut field.admin.components;
            components.after_input = vec!["/components/AfterInput.js#AfterInput".into()];
            components.before_input = vec!["/components/BeforeInput.js#BeforeInput".into()];
            field.required = true;
        }
    }
    fields.push(text("ogTitle").label("og:title").into());
    fields
}

pub fn config(config: Config) -> Config {
    config
        .collection(users::users())
        .collection(pages::pages())
        .collection(media::media())
        .collection(pages_with_imported_fields::pages_with_imported_fields())
        .global(site_settings::site_settings())
        .i18n(I18nOptions {
            supported_languages: [languages::en(), languages::es()].into(),
            translations: [(
                "es".to_string(),
                document! { "plugin-seo": { "autoGenerate": "Auto-génerar" } },
            )]
            .into(),
            ..I18nOptions::default()
        })
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .plugin(seo_plugin(
            SeoOptions::new()
                .collections(["pages"])
                .fields(fields)
                .generate_description(generate_description)
                .generate_image(|_| "generated-image")
                .generate_title(generate_title)
                .globals(["site-settings"])
                .tabbed_ui(true)
                .uploads_collection("media"),
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
