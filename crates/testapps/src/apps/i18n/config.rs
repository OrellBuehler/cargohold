use cargohold::{
    AdminConfig, Collection, Config, Global, I18n, I18nOptions, Label, Labels, TypescriptConfig,
    document, text,
};

fn collection1() -> Collection {
    Collection::new("collection1")
        .field(
            text("i18nFieldLabel")
                .label(Label::languages([("en", "en-label"), ("es", "es-label")])),
        )
        .field(
            text("fieldDefaultI18nValid").label(Label::new(|i18n: I18n| i18n.t("fields:addLabel"))),
        )
        .field(
            text("fieldDefaultI18nInvalid")
                .label(Label::new(|i18n: I18n| i18n.t("fields:addLabel2"))),
        )
        .field(
            text("fieldCustomI18nValidDefault")
                .label(Label::new(|i18n: I18n| i18n.t("fields:addLabel"))),
        )
        .field(
            text("fieldCustomI18nValidCustom")
                .label(Label::new(|i18n: I18n| i18n.t("general:test"))),
        )
        .field(
            text("fieldCustomI18nInvalid")
                .label(Label::new(|i18n: I18n| i18n.t("fields:addLabel2"))),
        )
        .labels(Labels::new(
            Label::languages([("en", "EN Collection 1"), ("es", "ES Collection 1")]),
            Label::languages([("en", "EN Collection 1s"), ("es", "ES Collection 1s")]),
        ))
        .versions(false)
}

fn global() -> Global {
    Global::new("global")
        .field(text("text"))
        .label(Label::languages([("en", "EN Global"), ("es", "ES Global")]))
        .versions(false)
}

pub fn config(config: Config) -> Config {
    config
        .admin(AdminConfig::new().components(document! {
            "afterDashboard": [
                "/ComponentWithDefaultI18n.js#ComponentWithDefaultI18n",
                "/ComponentWithCustomI18n.js#ComponentWithCustomI18n",
            ],
        }))
        .collection(collection1())
        .global(global())
        .i18n(I18nOptions {
            translations: [(
                "en".to_string(),
                document! { "general": { "test": "My custom translation" } },
            )]
            .into(),
            ..I18nOptions::default()
        })
        .typescript(TypescriptConfig::new().output_file("payload-types.ts"))
}
