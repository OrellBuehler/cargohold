use cargohold_contracts::Labels;

use crate::inflect::{is_plural, plural, singular};

pub fn to_words(text: &str) -> String {
    let words: Vec<_> = text
        .split(|character: char| character.is_whitespace() || character == '-')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut spaced = String::with_capacity(word.len());
            for (index, character) in word.chars().enumerate() {
                if index == 0 {
                    spaced.extend(character.to_uppercase());
                    continue;
                }
                if character.is_ascii_uppercase() {
                    spaced.push(' ');
                }
                spaced.push(character);
            }
            spaced
        })
        .collect();
    words.join(" ")
}

pub fn format_labels(slug: &str) -> Labels {
    let words = to_words(slug);
    if is_plural(slug) {
        Labels::new(singular(&words), words)
    } else {
        let plural = plural(&words);
        Labels::new(words, plural)
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    #[test]
    fn labels_match_payload() {
        for (slug, singular, plural) in [
            ("posts", "Post", "Posts"),
            ("relation", "Relation", "Relations"),
            ("dummy", "Dummy", "Dummies"),
            ("custom-id", "Custom Id", "Custom Ids"),
            ("categories", "Category", "Categories"),
            ("LargeDocuments", "Large Document", "Large Documents"),
            ("media-box", "Media Box", "Media Boxes"),
            ("media", "Media", "Media"),
        ] {
            assert_eq!(
                json!(format_labels(slug)),
                json!({ "plural": plural, "singular": singular })
            );
        }
    }
}
