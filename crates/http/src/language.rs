use cargohold_contracts::SanitizedConfig;
use http::{
    HeaderMap,
    header::{ACCEPT_LANGUAGE, COOKIE},
};

use crate::query::decode;

const KNOWN: &[&str] = &[
    "ar", "az", "bg", "bn-BD", "bn-IN", "ca", "cs", "da", "de", "en", "es", "et", "fa", "fr", "he",
    "hr", "hu", "hy", "id", "is", "it", "ja", "ko", "lt", "lv", "my", "nb", "nl", "pl", "pt", "ro",
    "rs", "rs-latin", "ru", "sk", "sl", "sv", "ta", "th", "tr", "uk", "vi", "zh", "zh-TW",
];

pub(crate) fn request_language(config: &SanitizedConfig, headers: &HeaderMap) -> String {
    let supported = &config.i18n.supported_languages;
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());
    let cookie = text(COOKIE).and_then(|cookies| {
        let name = format!("{}-lng", config.cookie_prefix);
        cookies
            .split(';')
            .filter_map(|cookie| cookie.split_once('='))
            .filter(|(key, _)| key.trim() == name)
            .map(|(_, value)| decode(value))
            .next_back()
    });
    cookie
        .filter(|language| supported.contains_key(language))
        .or_else(|| {
            text(ACCEPT_LANGUAGE)
                .and_then(preferred)
                .filter(|language| supported.contains_key(*language))
                .map(str::to_string)
        })
        .unwrap_or_else(|| config.i18n.fallback_language.clone())
}

fn preferred(header: &str) -> Option<&str> {
    let mut languages: Vec<_> = header
        .split(',')
        .map(|language| {
            let (language, quality) = language
                .trim()
                .split_once(";q=")
                .unwrap_or((language.trim(), ""));
            (language, quality.parse::<f64>().unwrap_or(1.0))
        })
        .collect();
    languages.sort_by(|(_, a), (_, b)| b.total_cmp(a));
    let is_known = |language: &&str| KNOWN.contains(language);
    languages.into_iter().find_map(|(language, _)| {
        let base = language.split('-').next().unwrap_or(language);
        [language, base].into_iter().find(is_known)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_match_payload() {
        for (header, expected) in [
            ("de-CH, de;q=0.9, en;q=0.8", Some("de")),
            ("en;q=0.5, fr;q=0.9", Some("fr")),
            ("zh-TW,zh;q=0.9", Some("zh-TW")),
            ("xx, es;q=0.1", Some("es")),
            ("*", None),
        ] {
            assert_eq!(preferred(header), expected, "{header}");
        }
    }
}
