use std::collections::HashSet;

use cargohold_contracts::{Error, Result};

const MAX_LENGTH: usize = 63;
const MAX_GENERATED_LENGTH: usize = 60;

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

pub(crate) fn table_name(name: String) -> Result<String> {
    if name.len() > MAX_LENGTH {
        return Err(Error::internal(format!(
            "Exceeded max identifier length for table or enum name of {MAX_LENGTH} characters. Invalid name: {name}"
        )));
    }
    Ok(name)
}

#[derive(Debug, Default)]
pub struct Names {
    indexes: HashSet<String>,
    foreign_keys: HashSet<String>,
}

impl Names {
    pub fn index(&mut self, name: &str) -> String {
        unique(&mut self.indexes, name, "_idx")
    }

    pub fn foreign_key(&mut self, name: &str) -> String {
        unique(&mut self.foreign_keys, name, "_fk")
    }
}

fn unique(taken: &mut HashSet<String>, name: &str, suffix: &str) -> String {
    let mut number = 0;
    loop {
        let suffix = match number {
            0 => suffix.into(),
            number => format!("_{number}{suffix}"),
        };
        let kept: String = name
            .chars()
            .take(MAX_GENERATED_LENGTH - suffix.len())
            .collect();
        let candidate = kept + &suffix;
        if taken.insert(candidate.clone()) {
            return candidate;
        }
        number += 1;
    }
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
        let mut names = Names::default();
        let long = "a".repeat(80);
        assert_eq!(names.index(&long), format!("{}_idx", "a".repeat(56)));
        assert_eq!(names.index(&long), format!("{}_1_idx", "a".repeat(54)));
        assert_eq!(names.foreign_key("posts_parent"), "posts_parent_fk");
    }
}
