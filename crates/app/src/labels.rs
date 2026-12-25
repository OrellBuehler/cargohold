use cargohold_contracts::Labels;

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

fn is_plural(word: &str) -> bool {
    word.ends_with('s') && !["ss", "us", "is"].iter().any(|end| word.ends_with(end))
}

fn singular(word: &str) -> String {
    if let Some(stem) = word.strip_suffix("ies") {
        return format!("{stem}y");
    }
    for end in ["sses", "shes", "ches", "xes"] {
        if word.ends_with(end) {
            return word[..word.len() - 2].into();
        }
    }
    word.strip_suffix('s').unwrap_or(word).into()
}

fn plural(word: &str) -> String {
    if let Some(stem) = word.strip_suffix('y')
        && !stem.ends_with(['a', 'e', 'i', 'o', 'u'])
    {
        return format!("{stem}ies");
    }
    if ["s", "sh", "ch", "x"].iter().any(|end| word.ends_with(end)) {
        return format!("{word}es");
    }
    format!("{word}s")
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
        ] {
            assert_eq!(
                json!(format_labels(slug)),
                json!({ "plural": plural, "singular": singular })
            );
        }
    }
}
