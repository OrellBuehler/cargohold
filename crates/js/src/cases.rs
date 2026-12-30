use icu_casemap::CaseMapper;
use icu_locale_core::{LanguageIdentifier, Locale};

const SPECIAL: &[&str] = &["az", "el", "lt", "tr"];

fn language(locale: &str) -> LanguageIdentifier {
    match Locale::try_from_str(locale) {
        Ok(locale) if SPECIAL.contains(&locale.id.language.as_str()) => locale.id,
        _ => LanguageIdentifier::UNKNOWN,
    }
}

pub fn upper(text: &str, locale: &str) -> String {
    CaseMapper::new()
        .uppercase_to_string(text, &language(locale))
        .into()
}

pub fn lower(text: &str, locale: &str) -> String {
    CaseMapper::new()
        .lowercase_to_string(text, &language(locale))
        .into()
}

#[cfg(test)]
mod tests {
    use crate::Js;

    #[test]
    fn the_case_of_a_text_follows_its_language() {
        let cases = [
            ("izmir ISIK", "tr", "İZMİR ISIK", "izmir ısık"),
            ("Istanbul", "de-CH", "ISTANBUL", "istanbul"),
            ("Istanbul", "undefined", "ISTANBUL", "istanbul"),
            ("Straße", "de", "STRASSE", "straße"),
            ("Άσος ή Μάιος", "el", "ΑΣΟΣ Ή ΜΑΪΟΣ", "άσος ή μάιος"),
            ("և", "hy", "ԵՒ", "և"),
            ("Ì", "lt", "Ì", "i̇̀"),
        ];
        for (text, locale, upper, lower) in cases {
            assert_eq!(text.upper_case_in(locale).as_deref(), Some(upper));
            assert_eq!(text.lower_case_in(locale).as_deref(), Some(lower));
        }
        assert_eq!(None::<&str>.upper_case_in("de"), None);
    }
}
