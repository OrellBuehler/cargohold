use cargohold_app::{is_plural, plural, singular};
use unicode_normalization::UnicodeNormalization;

pub struct Names {
    pub plural: String,
    pub singular: String,
}

pub fn joined_words(text: &str) -> String {
    let mut words = cargohold_app::to_words(text);
    words.retain(|character| !character.is_whitespace());
    words
}

pub fn from_slug(slug: &str) -> Names {
    let words = joined_words(slug);
    if is_plural(slug) {
        Names {
            singular: singular(&words),
            plural: words,
        }
    } else {
        Names {
            plural: plural(&words),
            singular: words,
        }
    }
}

pub fn format_name(name: &str) -> String {
    if let Some(name) = utc_offset(name) {
        return name;
    }
    let mut formatted = String::with_capacity(name.len() + 1);
    if name.starts_with(|first: char| first.is_ascii_digit()) {
        formatted.push('_');
    }
    for character in name.nfkd() {
        match character {
            '\u{300}'..='\u{36f}' | ' ' => {}
            '.' | '-' | '/' | '+' | ',' | '(' | ')' | '\'' | '[' | ']' => formatted.push('_'),
            other => formatted.push(other),
        }
    }
    if formatted.is_empty() {
        formatted.push('_');
    }
    formatted
}

fn utc_offset(name: &str) -> Option<String> {
    let (sign, digits) = match name.split_at_checked(1)? {
        ("+", digits) => ("PLUS", digits),
        ("-", digits) => ("MINUS", digits),
        _ => return None,
    };
    let (hours, minutes) = digits.split_once(':')?;
    let is_number = |text: &str| text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_digit());
    (is_number(hours) && is_number(minutes)).then(|| format!("_TZOFFSET_{sign}_{hours}_{minutes}"))
}

pub fn combine(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        format_name(name)
    } else {
        format_name(&format!("{parent}_{name}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_payload() {
        for (name, formatted) in [
            ("post", "post"),
            ("my-field", "my_field"),
            ("+05:30", "_TZOFFSET_PLUS_05_30"),
            ("-10:00", "_TZOFFSET_MINUS_10_00"),
            ("+5:30", "_5:30"),
            ("1st", "_1st"),
            ("Größe é", "Großee"),
            ("a.b (c) [d]", "a_b_c__d_"),
            ("", "_"),
        ] {
            assert_eq!(format_name(name), formatted, "{name}");
        }
    }
}
