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
        .field(text("fieldDefaultI18nValid").label(Label::new(field_default_i18n_valid_label)))
        .field(text("fieldDefaultI18nInvalid").label(Label::new(field_default_i18n_invalid_label)))
        .field(
            text("fieldCustomI18nValidDefault")
                .label(Label::new(field_custom_i18n_valid_default_label)),
        )
        .field(
            text("fieldCustomI18nValidCustom")
                .label(Label::new(field_custom_i18n_valid_custom_label)),
        )
        .field(text("fieldCustomI18nInvalid").label(Label::new(field_custom_i18n_invalid_label)))
        .labels(Labels::new(
            Label::languages([("en", "EN Collection 1"), ("es", "ES Collection 1")]),
            Label::languages([("en", "EN Collection 1s"), ("es", "ES Collection 1s")]),
        ))
        .versions(false)
}

// Not ported yet: i18n/config.ts:62
//
// ({ t }) => t('fields:addLabel')
fn field_default_i18n_valid_label(_: I18n) -> String {
    String::new()
}

// Not ported yet: i18n/config.ts:68
//
// ({ t }) => t('fields:addLabel2')
fn field_default_i18n_invalid_label(_: I18n) -> String {
    String::new()
}

// Not ported yet: i18n/config.ts:73
//
// ({ t }: { t: TFunction<CustomTranslationsKeys | DefaultTranslationKeys> }) =>
// t('fields:addLabel')
fn field_custom_i18n_valid_default_label(_: I18n) -> String {
    String::new()
}

// Not ported yet: i18n/config.ts:79
//
// ({ t }: { t: TFunction<CustomTranslationsKeys | DefaultTranslationKeys> }) =>
// t('general:test')
fn field_custom_i18n_valid_custom_label(_: I18n) -> String {
    String::new()
}

// Not ported yet: i18n/config.ts:85
//
// ({ t }: { t: TFunction<CustomTranslationsKeys | DefaultTranslationKeys> }) =>
// // @ts-expect-error // Keep the ts-expect-error comment. This NEEDS to throw an error
// t('fields:addLabel2')
fn field_custom_i18n_invalid_label(_: I18n) -> String {
    String::new()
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
