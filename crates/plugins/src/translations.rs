use cargohold_contracts::{Config, Document, Label, Value};
use indexmap::IndexMap;

pub(crate) fn translated(key: &'static str) -> Label {
    Label::new(move |i18n| i18n.t(key))
}

pub(crate) fn add_translations(config: &mut Config, texts: &str) {
    let translations = read_translations(texts);
    add(config, translations);
}

pub(crate) fn add_translations_of_languages(config: &mut Config, texts: &str) {
    let translations = read_translations(texts);
    let languages = config.settings.i18n.supported_languages.keys();
    let mut languages: Vec<_> = languages.cloned().collect();
    if languages.is_empty() {
        languages.push("en".into());
    }
    let of_language = |language: String| {
        let texts = translations.get(&language).or(translations.get("en"));
        let texts = texts.cloned().unwrap_or_default();
        (language, texts)
    };
    let translations = languages.into_iter().map(of_language).collect();
    add(config, translations);
}

fn add(config: &mut Config, mut translations: IndexMap<String, Document>) {
    for (language, own) in std::mem::take(&mut config.settings.i18n.translations) {
        merge(translations.entry(language).or_default(), own);
    }
    config.settings.i18n.translations = translations;
}

pub(crate) fn read_translations(texts: &str) -> IndexMap<String, Document> {
    serde_json::from_str(texts).expect("the texts of the plugins are valid")
}

fn merge(texts: &mut Document, own: Document) {
    for (key, value) in own {
        match (texts.get_mut(&key), value) {
            (Some(Value::Object(texts)), Value::Object(own)) => merge(texts, own),
            (_, value) => {
                texts.insert(key, value);
            }
        }
    }
}
