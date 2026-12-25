type Rule = (
    &'static [&'static str],
    &'static [&'static str],
    &'static str,
);

const IRREGULAR: [(&str, &str); 45] = [
    ("i", "we"),
    ("me", "us"),
    ("he", "they"),
    ("she", "they"),
    ("them", "them"),
    ("myself", "ourselves"),
    ("yourself", "yourselves"),
    ("itself", "themselves"),
    ("herself", "themselves"),
    ("himself", "themselves"),
    ("themself", "themselves"),
    ("is", "are"),
    ("was", "were"),
    ("has", "have"),
    ("this", "these"),
    ("that", "those"),
    ("echo", "echoes"),
    ("dingo", "dingoes"),
    ("volcano", "volcanoes"),
    ("tornado", "tornadoes"),
    ("torpedo", "torpedoes"),
    ("genus", "genera"),
    ("viscus", "viscera"),
    ("stigma", "stigmata"),
    ("stoma", "stomata"),
    ("dogma", "dogmata"),
    ("lemma", "lemmata"),
    ("schema", "schemata"),
    ("anathema", "anathemata"),
    ("ox", "oxen"),
    ("axe", "axes"),
    ("die", "dice"),
    ("yes", "yeses"),
    ("foot", "feet"),
    ("eave", "eaves"),
    ("goose", "geese"),
    ("tooth", "teeth"),
    ("quiz", "quizzes"),
    ("human", "humans"),
    ("proof", "proofs"),
    ("carve", "carves"),
    ("valve", "valves"),
    ("looey", "looies"),
    ("thief", "thieves"),
    ("groove", "grooves"),
];

const IRREGULAR_COMPOUNDS: [(&str, &str); 2] = [("pickaxe", "pickaxes"), ("passerby", "passersby")];

const UNCOUNTABLE: &str = " adulthood advice agenda aid aircraft alcohol ammo analytics anime \
    athletics audio bison blood bream buffalo butter carp cash chassis chess clothing cod commerce \
    cooperation corps debris diabetes digestion elk energy equipment excretion expertise firmware \
    flounder fun gallows garbage graffiti hardware headquarters health herpes highjinks homework \
    housework information jeans justice kudos labour literature machinery mackerel mail media mews \
    moose music mud manga news only personnel pike plankton pliers police pollution premises rain \
    research rice salmon scissors series sewage shambles shrimp software species staff swine tennis \
    traffic transportation trout tuna wealth welfare whiting wildebeest wildlife you ";

const UNCHANGED: Rule = (
    &[
        "pok[eé]mon",
        "[^aeiou]ese",
        "deer",
        "fish",
        "measles",
        "o[iu]s",
        "pox",
        "sheep",
    ],
    &[""],
    "",
);

const LATIN_US: &[&str] = &[
    "alumn", "syllab", "vir", "radi", "nucle", "fung", "cact", "stimul", "termin", "bacill", "foc",
    "uter", "loc", "strat",
];

const PLURAL: [Rule; 24] = [
    UNCHANGED,
    (&["^thou"], &[""], "you"),
    (&["m"], &["an", "en"], "en"),
    (&["child"], &["ren", ""], "ren"),
    (&["pe"], &["rson", "ople"], "ople"),
    (&["eaux"], &[""], ""),
    (&["<titm", "<m", "<l"], &["ice", "ouse"], "ice"),
    (
        &["matr", "cod", "mur", "sil", "vert", "ind", "append"],
        &["ix", "ex"],
        "ices",
    ),
    (&["x", "ch", "ss", "sh", "zz"], &[""], "es"),
    (&["[^ch][ieo][ln]"], &["ey"], "ies"),
    (&["[^aeiouy]", "qu"], &["y"], "ies"),
    (&["kni", "wi", "li"], &["fe"], "ves"),
    (&["ar", "l", "ea", "eo", "oa", "hoo"], &["f"], "ves"),
    (&["s"], &["is"], "es"),
    (
        &[
            "apheli",
            "hyperbat",
            "periheli",
            "asyndet",
            "noumen",
            "phenomen",
            "criteri",
            "organ",
            "prolegomen",
            "hedr",
            "automat",
        ],
        &["a", "on"],
        "a",
    ),
    (
        &[
            "agend",
            "addend",
            "millenni",
            "dat",
            "extrem",
            "bacteri",
            "desiderat",
            "strat",
            "candelabr",
            "errat",
            "ov",
            "symposi",
            "curricul",
            "automat",
            "quor",
        ],
        &["a", "um"],
        "a",
    ),
    (&["her", "at", "gr"], &["o"], "oes"),
    (&["seraph", "cherub"], &["im", ""], "im"),
    (&["alumn", "alg", "vertebr"], &["a", "ae"], "ae"),
    (LATIN_US, &["us", "i"], "i"),
    (&["[^l]ias", "[aeiou]las", "[ejzr]as", "[iu]am"], &[""], ""),
    (&["e[mn]u"], &["s", ""], "s"),
    (&["alias", "[^aou]us", "t[lm]as", "gas", "ris"], &[""], "es"),
    (&["ax", "test"], &["is"], "es"),
];

const SINGULAR: [Rule; 24] = [
    UNCHANGED,
    (&["m"], &["en"], "an"),
    (&["eau"], &["x", ""], ""),
    (&["child"], &["ren"], ""),
    (&["pe"], &["rson", "ople"], "rson"),
    (&["matr", "append"], &["ices"], "ix"),
    (&["cod", "mur", "sil", "vert", "ind"], &["ices"], "ex"),
    (&["alumn", "alg", "vertebr"], &["ae"], "a"),
    (
        &[
            "apheli",
            "hyperbat",
            "periheli",
            "asyndet",
            "noumen",
            "phenomen",
            "criteri",
            "organ",
            "prolegomen",
            "hedr",
            "automat",
        ],
        &["a"],
        "on",
    ),
    (
        &[
            "agend",
            "addend",
            "millenni",
            "dat",
            "extrem",
            "bacteri",
            "desiderat",
            "strat",
            "candelabr",
            "errat",
            "ov",
            "symposi",
            "curricul",
            "quor",
        ],
        &["a"],
        "um",
    ),
    (LATIN_US, &["us", "i"], "us"),
    (&["test"], &["is", "es"], "is"),
    (&["movie", "twelve", "abuse", "e[mn]u"], &["s"], ""),
    (
        &[
            "analy", "diagno", "parenthe", "progno", "synop", "the", "empha", "cri", "ne",
        ],
        &["sis", "ses"],
        "sis",
    ),
    (
        &[
            "x",
            "ch",
            "ss",
            "sh",
            "zz",
            "tto",
            "go",
            "cho",
            "alias",
            "[^aou]us",
            "t[lm]as",
            "gas",
            "hero",
            "ato",
            "gro",
            "[aeiou]ris",
        ],
        &["es", ""],
        "",
    ),
    (&["seraph", "cherub"], &["im"], ""),
    (&["<titm", "<m", "<l"], &["ice"], "ouse"),
    (&["<mon", "<smil"], &["ies"], "ey"),
    (
        &[
            "<p", "<l", "<zomb", "<neckt", "<crosst", "<t", "<coll", "<faer", "<food", "<gen",
            "<goon", "<group", "<lass", "<talk", "<goal", "<cut",
        ],
        &["ies"],
        "ie",
    ),
    (&[""], &["ies"], "y"),
    (&["ar", "wol", "[ae]l", "[eo][ao]"], &["ves"], "f"),
    (
        &[
            "wi", "kni", "afterli", "halfli", "highli", "lowli", "midli", "nonli", "nightli", "<li",
        ],
        &["ves"],
        "fe",
    ),
    (&["ss"], &[""], ""),
    (&[""], &["s"], ""),
];

fn ends_with(word: &[char], pattern: &str) -> Option<usize> {
    let mut end = word.len();
    let mut pattern = pattern;
    while let Some(last) = pattern.chars().next_back() {
        match last {
            '^' => return (end == 0).then_some(end),
            '<' => {
                let boundary =
                    |character: &char| !(character.is_ascii_alphanumeric() || *character == '_');
                return (end == 0 || boundary(&word[end - 1])).then_some(end);
            }
            ']' => {
                let start = pattern.rfind('[')?;
                let class = &pattern[start + 1..pattern.len() - 1];
                let (class, is_inside) = match class.strip_prefix('^') {
                    Some(class) => (class, false),
                    None => (class, true),
                };
                end = end.checked_sub(1)?;
                if class.contains(word[end]) != is_inside {
                    return None;
                }
                pattern = &pattern[..start];
            }
            character => {
                end = end.checked_sub(1)?;
                if word[end] != character {
                    return None;
                }
                pattern = &pattern[..pattern.len() - character.len_utf8()];
            }
        }
    }
    Some(end)
}

fn restore_case(word: &str, token: &str) -> String {
    if word == token {
        return token.into();
    }
    if word == word.to_lowercase() {
        return token.to_lowercase();
    }
    if word == word.to_uppercase() {
        return token.to_uppercase();
    }
    let token = token.to_lowercase();
    match word.chars().next() {
        Some(first) if first.is_uppercase() => capitalize(&token),
        _ => token,
    }
}

pub(crate) fn capitalize(text: &str) -> String {
    let mut characters = text.chars();
    characters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(characters).collect()
    })
}

fn apply(word: &str, rules: &[Rule]) -> Option<String> {
    let characters: Vec<char> = word.chars().collect();
    let lower: Vec<char> = word
        .chars()
        .map(|character| character.to_ascii_lowercase())
        .collect();
    for (stems, endings, replacement) in rules {
        let found = endings
            .iter()
            .filter_map(|ending| {
                let stem_end = ends_with(&lower, ending)?;
                let start = stems
                    .iter()
                    .filter_map(|stem| ends_with(&lower[..stem_end], stem))
                    .min()?;
                Some((start, stem_end))
            })
            .min();
        if let Some((start, stem_end)) = found {
            let text = |characters: &[char]| characters.iter().collect::<String>();
            let matched = text(&characters[start..]);
            let stem = match stems[0].starts_with('^') {
                true => String::new(),
                false => text(&characters[start..stem_end]),
            };
            return Some(
                text(&characters[..start])
                    + &restore_case(&matched, &format!("{stem}{replacement}")),
            );
        }
    }
    None
}

fn irregular() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    IRREGULAR.iter().chain(&IRREGULAR_COMPOUNDS)
}

fn is_uncountable(token: &str) -> bool {
    token.is_empty() || UNCOUNTABLE.contains(&format!(" {token} "))
}

pub(crate) fn plural(word: &str) -> String {
    let token = word.to_lowercase();
    if irregular().any(|(_, plural)| *plural == token) {
        return word.into();
    }
    if let Some((_, plural)) = irregular().find(|(singular, _)| *singular == token) {
        return restore_case(word, plural);
    }
    if is_uncountable(&token) {
        return word.into();
    }
    apply(word, &PLURAL).unwrap_or_else(|| {
        let last = word.chars().next_back().unwrap_or_default();
        if !last.is_ascii() || last == 's' || last == 'S' {
            return word.into();
        }
        format!("{word}{}", restore_case(&last.to_string(), "s"))
    })
}

pub(crate) fn singular(word: &str) -> String {
    let token = word.to_lowercase();
    if irregular().any(|(singular, _)| *singular == token) {
        return word.into();
    }
    if let Some((singular, _)) = irregular()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .find(|(_, plural)| *plural == token)
    {
        return restore_case(word, singular);
    }
    if is_uncountable(&token) {
        return word.into();
    }
    apply(word, &SINGULAR).unwrap_or_else(|| word.into())
}

pub(crate) fn is_plural(word: &str) -> bool {
    let token = word.to_lowercase();
    if irregular().any(|(_, plural)| *plural == token) {
        return true;
    }
    if irregular().any(|(singular, _)| *singular == token) {
        return false;
    }
    is_uncountable(&token) || plural(&token) == token
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_follow_payload() {
        for (one, many) in [
            ("Post", "Posts"),
            ("Category", "Categories"),
            ("Media", "Media"),
            ("Person", "People"),
            ("Child", "Children"),
            ("Box", "Boxes"),
            ("Index", "Indices"),
            ("Series", "Series"),
            ("Key", "Keys"),
            ("Wolf", "Wolves"),
            ("Analysis", "Analyses"),
            ("Hero", "Heroes"),
            ("CTA", "CTAS"),
            ("Quiz", "Quizzes"),
            ("Movie", "Movies"),
            ("Address", "Addresses"),
            ("Mouse", "Mice"),
            ("Custom Id", "Custom Ids"),
        ] {
            assert_eq!(plural(one), many);
            assert_eq!(singular(many), one);
            assert!(is_plural(many), "{many}");
            assert!(one == many || !is_plural(one), "{one}");
        }
    }
}
