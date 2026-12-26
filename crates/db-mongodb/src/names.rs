use std::sync::LazyLock;

use cargohold_contracts::DbName;
use regress::Regex;

const UNCOUNTABLE: [&str; 27] = [
    "advice",
    "energy",
    "excretion",
    "digestion",
    "cooperation",
    "health",
    "justice",
    "labour",
    "machinery",
    "equipment",
    "information",
    "pollution",
    "sewage",
    "paper",
    "money",
    "species",
    "series",
    "rain",
    "rice",
    "fish",
    "sheep",
    "moose",
    "deer",
    "news",
    "expertise",
    "status",
    "media",
];

const PLURALS: [(&str, &str); 24] = [
    ("human$", "humans"),
    ("(m|wom)an$", "$1en"),
    ("(pe)rson$", "$1ople"),
    ("(child)$", "$1ren"),
    ("^(ox)$", "$1en"),
    ("(ax|test)is$", "$1es"),
    ("(octop|cact|foc|fung|nucle)us$", "$1i"),
    ("(alias|status|virus)$", "$1es"),
    ("(bu)s$", "$1ses"),
    ("(buffal|tomat|potat)o$", "$1oes"),
    ("([ti])um$", "$1a"),
    ("sis$", "ses"),
    ("(?:([^f])fe|([lr])f)$", "$1$2ves"),
    ("(hive)$", "$1s"),
    ("([^aeiouy]|qu)y$", "$1ies"),
    ("(x|ch|ss|sh)$", "$1es"),
    ("(matr|vert|ind)ix|ex$", "$1ices"),
    ("([m|l])ouse$", "$1ice"),
    ("(kn|w|l)ife$", "$1ives"),
    ("(quiz)$", "$1zes"),
    ("^goose$", "geese"),
    ("s$", "s"),
    ("([^a-z])$", "$1"),
    ("$", "s"),
];

static RULES: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    PLURALS
        .iter()
        .filter_map(|&(pattern, plural)| Some((Regex::new(pattern).ok()?, plural)))
        .collect()
});

pub(crate) fn plural(name: &str) -> String {
    let name = name.to_lowercase();
    if UNCOUNTABLE.contains(&name.as_str()) {
        return name;
    }
    let rule = RULES.iter().find(|(rule, _)| rule.find(&name).is_some());
    rule.map_or_else(
        || name.clone(),
        |(rule, plural)| rule.replace_all(&name, plural),
    )
}

pub(crate) fn stored_name(slug: &str, custom: Option<&DbName>, is_versions: bool) -> String {
    let name = custom.map_or_else(|| slug.to_string(), |custom| custom.resolve(None));
    if is_versions {
        format!("_{name}_versions")
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collections_are_named_like_mongoose_names_them() {
        for (name, expected) in [
            ("posts", "posts"),
            ("Category", "categories"),
            ("payload-kv", "payload-kvs"),
            ("person", "people"),
            ("woman", "women"),
            ("status", "status"),
            ("bus", "buses"),
            ("leaf", "leafs"),
            ("knife", "knives"),
            ("wolf", "wolves"),
            ("box", "boxes"),
            ("index", "indexes"),
            ("matrix", "matrixes"),
            ("mouse", "mice"),
            ("page2", "page2"),
            ("quiz", "quizzes"),
            ("day", "days"),
            ("house", "houses"),
            ("ex", "exes"),
            ("testis", "testes"),
            ("cactus", "cacti"),
            ("datum", "data"),
            ("basis", "bases"),
            ("chief", "chiefs"),
            ("x_y", "x_ies"),
            ("human", "humans"),
            ("media", "media"),
        ] {
            assert_eq!(plural(name), expected, "{name}");
        }
    }
}
