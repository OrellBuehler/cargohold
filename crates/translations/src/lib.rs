use std::sync::Arc;

use cargohold_contracts::Language;

macro_rules! languages {
    ($($function:ident $code:literal)+) => {
        $(pub fn $function() -> (String, Arc<Language>) {
            read($code, include_str!(concat!("../languages/", $code, ".json")))
        })+

        pub fn all() -> Vec<(String, Arc<Language>)> {
            vec![$($function()),+]
        }
    };
}

fn read(code: &str, json: &str) -> (String, Arc<Language>) {
    let language = serde_json::from_str(json).expect("the language files are valid");
    (code.into(), Arc::new(language))
}

languages! {
    ar "ar"
    az "az"
    bg "bg"
    bn_bd "bn-BD"
    bn_in "bn-IN"
    ca "ca"
    cs "cs"
    da "da"
    de "de"
    en "en"
    es "es"
    et "et"
    fa "fa"
    fr "fr"
    he "he"
    hr "hr"
    hu "hu"
    hy "hy"
    id "id"
    is "is"
    it "it"
    ja "ja"
    ko "ko"
    lt "lt"
    lv "lv"
    my "my"
    nb "nb"
    nl "nl"
    pl "pl"
    pt "pt"
    ro "ro"
    rs "rs"
    rs_latin "rs-latin"
    ru "ru"
    sk "sk"
    sl "sl"
    sv "sv"
    ta "ta"
    th "th"
    tr "tr"
    uk "uk"
    vi "vi"
    zh "zh"
    zh_tw "zh-TW"
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::I18nOptions;

    use super::*;

    #[test]
    fn every_language_has_the_english_groups() {
        let (_, english) = en();
        for (code, language) in all() {
            assert!(!language.date_fns_key.is_empty(), "{code}");
            for group in english.translations.keys() {
                assert!(language.translations.contains_key(group), "{code} {group}");
            }
        }
    }

    #[test]
    fn languages_are_used_by_their_code() {
        let options = I18nOptions {
            supported_languages: [en(), de()].into_iter().collect(),
            ..I18nOptions::default()
        };
        assert_eq!(options.language("de").t("general:cancel"), "Abbrechen");
        assert_eq!(options.language("fr").t("general:cancel"), "Cancel");
    }
}
