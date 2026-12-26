use cargohold::{
    Component, Config, Field, FieldBuilder, FieldComponents, FindById, I18nOptions, LocalApi,
    Localization, Result, TextField, TypescriptConfig, document,
    js::{Js, Prop, change_field},
    languages,
    plugins::seo::{GenerateArgs, SeoOptions, seo_plugin},
    text,
};

use crate::apps::plugin_seo::{
    collections::{media, pages, pages_with_imported_fields, users},
    globals::site_settings,
};

async fn generate_title(args: GenerateArgs) -> Result<String> {
    if args.doc.prop("id").is_truthy() {
        let stored_page = args
            .req
            .cms
            .find_by_id(
                FindById::new("pages", args.doc.prop("id").to_id())
                    .disable_errors(true)
                    .override_access(true)
                    .trash(true),
            )
            .await?;
        return Ok(format!(
            "Website.com — {}",
            stored_page
                .prop("title")
                .truthy_or(args.doc.prop("title"))
                .to_text()
        ));
    }
    Ok(format!(
        "Website.com — {}",
        args.doc.prop("title").to_text()
    ))
}

fn generate_description(args: GenerateArgs) -> String {
    args.doc
        .prop("excerpt")
        .truthy_or("generated description")
        .to_text()
}

fn seo_fields(mut fields: Vec<Field>) -> Vec<Field> {
    change_field(
        &mut fields,
        "title",
        |mut field: FieldBuilder<TextField>| {
            field.base.admin = field.base.admin.components(FieldComponents {
                field: Some(Component::with_props(
                    "@payloadcms/plugin-seo/client#MetaTitleComponent",
                    document! { "hasGenerateTitleFn": true },
                )),
                after_input: vec!["/components/AfterInput.js#AfterInput".into()],
                before_input: vec!["/components/BeforeInput.js#BeforeInput".into()],
                ..FieldComponents::default()
            });
            field.required()
        },
    );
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
                .fields(seo_fields)
                .generate_description(generate_description)
                .generate_image(|_| "generated-image")
                .generate_title(generate_title)
                .globals(["site-settings"])
                .tabbed_ui(true)
                .uploads_collection("media"),
        ))
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
