use std::collections::HashSet;

use cargohold_contracts::{Error, Result};

use crate::Dialect;

pub const MAX_LENGTH: usize = 63;
const MAX_GENERATED_LENGTH: usize = MAX_LENGTH - 3;

fn is_separator(character: char) -> bool {
    !character.is_ascii_alphanumeric()
}

pub fn snake_case(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let has_camel_case = characters.windows(2).any(|pair| {
        pair[0].is_ascii_alphabetic()
            && pair[1].is_ascii_alphabetic()
            && pair[0].is_ascii_lowercase() != pair[1].is_ascii_lowercase()
    });
    let has_word_separator = text
        .chars()
        .any(|character| character.is_whitespace() || "_-.:".contains(character));
    let spaced = if has_camel_case && !has_word_separator {
        split_camel_case(&characters)
    } else {
        text.into()
    };
    spaced
        .to_lowercase()
        .split(is_separator)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

fn split_camel_case(characters: &[char]) -> String {
    let mut output = String::new();
    let mut index = 0;
    while let Some(character) = characters.get(index) {
        output.push(*character);
        index += 1;
        while let Some(upper) = characters
            .get(index)
            .filter(|next| next.is_ascii_uppercase())
        {
            output.push(' ');
            output.push(*upper);
            index += 1;
        }
    }
    output
}

fn cut(name: &str, length: usize) -> String {
    name.chars().take(length).collect()
}

pub fn exceeds_limit(dialect: Dialect, name: &str) -> bool {
    dialect == Dialect::Postgres && name.chars().count() > MAX_LENGTH
}

pub fn checked(name: String) -> Result<String> {
    if name.chars().count() > MAX_LENGTH {
        return Err(Error::internal(format!(
            "Exceeded max identifier length for table or enum name of {MAX_LENGTH} characters. Invalid name: {name}.\nTip: You can use the dbName property to reduce the table name length.\n      "
        )));
    }
    Ok(name)
}

pub fn fit(dialect: Dialect, name: &str, suffix: &str) -> String {
    let full = format!("{name}{suffix}");
    if !exceeds_limit(dialect, &full) {
        return full;
    }
    let hash = full.encode_utf16().fold(0x811c_9dc5_u32, |hash, unit| {
        (hash ^ u32::from(unit)).wrapping_mul(0x0100_0193)
    });
    let tail = format!("_{hash:08x}{suffix}");
    cut(name, MAX_LENGTH - tail.len()) + &tail
}

pub fn with_suffix(name: &str, suffix: &str) -> String {
    cut(name, MAX_LENGTH - suffix.len()) + suffix
}

pub fn numbered(name: &str, suffix: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let mut number = 0;
    loop {
        let suffix = match number {
            0 => suffix.into(),
            number => format!("_{number}{suffix}"),
        };
        let candidate = cut(name, MAX_GENERATED_LENGTH - suffix.len()) + &suffix;
        if !is_taken(&candidate) {
            return candidate;
        }
        number += 1;
    }
}

pub fn unique(taken: &mut HashSet<String>, name: &str, suffix: &str) -> String {
    let name = numbered(name, suffix, |candidate| taken.contains(candidate));
    taken.insert(name.clone());
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_payload() {
        for (name, expected) in [
            ("posts", "posts"),
            ("custom-id-number", "custom_id_number"),
            ("fakeLocalization", "fake_localization"),
            ("relationMultiRelationTo", "relation_multi_relation_to"),
            ("D1", "d1"),
            ("HTMLParser", "h_t_m_l_parser"),
            ("ogImage-URL", "ogimage_url"),
            ("_status", "status"),
            ("someURL", "some_u_r_l"),
            ("aB9C", "a_b9_c"),
            ("a1B", "a1b"),
            ("x.yZ", "x_yz"),
        ] {
            assert_eq!(snake_case(name), expected, "{name}");
        }
    }

    #[test]
    fn long_and_repeated_names_get_shorter_and_numbered() {
        let mut names = HashSet::new();
        let long = "a".repeat(80);
        let mut index = |name: &str| unique(&mut names, name, "_idx");
        assert_eq!(index(&long), format!("{}_idx", "a".repeat(56)));
        assert_eq!(index(&long), format!("{}_1_idx", "a".repeat(54)));
        assert_eq!(index("posts_title"), "posts_title_idx");
    }
}
