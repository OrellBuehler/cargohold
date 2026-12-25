use cargohold::{AdminConfig, Config, Localization, TypescriptConfig, document, richtext::lexical};

use crate::apps::plugin_form_builder::collections::{documents, media, pages, users};

// Not ported yet: plugins (formBuilderPlugin), plugin-form-builder/config.ts:67
pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().components(document! {
            "afterNavLinks": ["/components/AfterNavLinks/index.js#AfterNavLinks"],
            "views": {
                "uploadFormTest": {
                    "Component": "/components/views/UploadFormTest/index.js#UploadFormTestView",
                    "path": "/upload-form-test",
                },
            },
        }))
        .collection(pages::pages())
        .collection(users::users())
        .collection(media::media())
        .collection(documents::documents())
        .editor(lexical())
        .localization(
            Localization::new(vec!["en".into(), "es".into(), "de".into()], "en").fallback(true),
        )
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
