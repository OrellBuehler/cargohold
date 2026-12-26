use std::{cmp::Ordering, sync::LazyLock};

use cargohold_contracts::{Document, Value};

use crate::{Js, Pattern, Prop, Search, View, add, assign::put, pattern, pattern::all, sort::sort};

const ASTRAL: &str = r"\u{10000}-\u{10ffff}";
const REGIONAL: &str = r"[\u{1f1e6}-\u{1f1ff}]{2}";
const MARK: &str = r"[\u0300-\u036f\ufe20-\ufe2f\u20d0-\u20ff]";
const SKIN: &str = r"[\u{1f3fb}-\u{1f3ff}]";

static AFTER: LazyLock<String> = LazyLock::new(|| {
    let own = format!(r"[\ufe0e\ufe0f]?(?:{MARK}|{SKIN})?");
    format!(r"{own}(?:\u200d(?:[^{ASTRAL}]|{REGIONAL}|[{ASTRAL}]){own})*")
});

static SYMBOL: LazyLock<Pattern> = LazyLock::new(|| {
    let letter = format!("[^{ASTRAL}]{MARK}?|{REGIONAL}|[{ASTRAL}]");
    let source = format!("{SKIN}(?={SKIN})|(?:{letter}){}", *AFTER);
    Pattern::known(&source, "gu")
});

static WORD: LazyLock<Pattern> = LazyLock::new(|| {
    let upper = r"A-Z\xc0-\xd6\xd8-\xde";
    let lower = r"a-z\xdf-\xf6\xf8-\xff";
    let between = concat!(
        r"\x00-\x2f\x3a-\x40\x5b-\x60\x7b-\xbf\xd7\xf7",
        r"\u1680\u180e\u2000-\u206f\u3000\ufeff"
    );
    let other = format!(r"[^{ASTRAL}{between}\d\u2700-\u27bf{lower}{upper}]");
    let any_lower = format!("(?:[{lower}]|{other})");
    let any_upper = format!("(?:[{upper}]|{other})");
    let short_lower = "(?:['\u{2019}](?:d|ll|m|re|s|t|ve))?";
    let short_upper = "(?:['\u{2019}](?:D|LL|M|RE|S|T|VE))?";
    let words = [
        format!("[{upper}]?[{lower}]+{short_lower}(?=[{between}]|[{upper}]|$)"),
        format!("{any_upper}+{short_upper}(?=[{between}]|[{upper}]{any_lower}|$)"),
        format!("[{upper}]?{any_lower}+{short_lower}"),
        format!("[{upper}]+{short_upper}"),
        r"\d*(?:1ST|2ND|3RD|(?![123])\dTH)(?=\b|[a-z_])".into(),
        r"\d*(?:1st|2nd|3rd|(?![123])\dth)(?=\b|[A-Z_])".into(),
        r"\d+".into(),
        format!(r"(?:[\u2700-\u27bf]|{REGIONAL}|[{ASTRAL}]){}", *AFTER),
    ];
    Pattern::known(&words.join("|"), "gu")
});

const LETTERS: [(&str, &str); 48] = [
    ("A", "ÀÁÂÃÄÅĀĂĄ"),
    ("a", "àáâãäåāăą"),
    ("C", "ÇĆĈĊČ"),
    ("c", "çćĉċč"),
    ("D", "ÐĎĐ"),
    ("d", "ðďđ"),
    ("E", "ÈÉÊËĒĔĖĘĚ"),
    ("e", "èéêëēĕėęě"),
    ("I", "ÌÍÎÏĨĪĬĮİ"),
    ("i", "ìíîïĩīĭįı"),
    ("N", "ÑŃŅŇŊ"),
    ("n", "ñńņňŋ"),
    ("O", "ÒÓÔÕÖØŌŎŐ"),
    ("o", "òóôõöøōŏő"),
    ("U", "ÙÚÛÜŨŪŬŮŰŲ"),
    ("u", "ùúûüũūŭůűų"),
    ("Y", "ÝŶŸ"),
    ("y", "ýÿŷ"),
    ("Ae", "Æ"),
    ("ae", "æ"),
    ("Th", "Þ"),
    ("th", "þ"),
    ("ss", "ß"),
    ("G", "ĜĞĠĢ"),
    ("g", "ĝğġģ"),
    ("H", "ĤĦ"),
    ("h", "ĥħ"),
    ("J", "Ĵ"),
    ("j", "ĵ"),
    ("K", "Ķ"),
    ("k", "ķĸ"),
    ("L", "ĹĻĽĿŁ"),
    ("l", "ĺļľŀł"),
    ("R", "ŔŖŘ"),
    ("r", "ŕŗř"),
    ("S", "ŚŜŞŠ"),
    ("s", "śŝşšſ"),
    ("T", "ŢŤŦ"),
    ("t", "ţťŧ"),
    ("W", "Ŵ"),
    ("w", "ŵ"),
    ("Z", "ŹŻŽ"),
    ("z", "źżž"),
    ("IJ", "Ĳ"),
    ("ij", "ĳ"),
    ("Oe", "Œ"),
    ("oe", "œ"),
    ("'n", "ŉ"),
];

pub fn get<'a>(object: impl Prop<'a> + Copy, path: impl Js) -> Option<&'a Value> {
    let text = path.to_text();
    let is_name = path.list().is_none()
        && (!pattern!(r#"\.|\[(?:[^[\]]*|(["'])(?:(?!\1)[^\\]|\\.)*?\1)\]"#).test(&text)
            || object.has(&text));
    if is_name {
        return object.prop(&text);
    }
    let path = match path.list() {
        Some(names) => names.iter().map(Js::to_text).collect(),
        None => names_of(&text),
    };
    let (first, rest) = path.split_first()?;
    let start = object.prop(first);
    rest.iter().fold(start, |value, name| value.prop(name))
}

fn names_of(path: &str) -> Vec<String> {
    let names = pattern!(
        r#"[^.[\]]+|\[(?:(-?\d+(?:\.\d+)?)|(["'])((?:(?!\2)[^\\]|\\.)*?)\2)\]|(?=(?:\.|\[\])(?:\.|\[\]|$))"#,
        "g"
    );
    let start = path.starts_with('.').then(String::new);
    let names = all(path, names).into_iter().map(|found| {
        let quoted = found.group(3).map(str::to_string);
        let quoted = quoted.replaced(pattern!(r"\\(\\)?", "g"), "$1");
        quoted.unwrap_or_else(|| found.group(1).or(found.group(0)).to_text())
    });
    start.into_iter().chain(names).collect()
}

pub fn is_empty(value: impl Js) -> bool {
    match value.view() {
        View::Text(text) => text.is_empty(),
        View::Array(items) => items.is_empty(),
        View::Object(object) => object.is_empty(),
        _ => true,
    }
}

pub fn is_equal(left: impl Js, right: impl Js) -> bool {
    match (left.view(), right.view()) {
        (View::Undefined, View::Undefined) | (View::Null, View::Null) => true,
        (View::Bool(left), View::Bool(right)) => left == right,
        (View::Number(left), View::Number(right)) => {
            left == right || (left.is_nan() && right.is_nan())
        }
        (View::Text(left), View::Text(right)) => left == right,
        (View::Array(left), View::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| is_equal(left, right))
        }
        (View::Object(left), View::Object(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .all(|(name, value)| right.has(name) && is_equal(value, right.prop(name)))
        }
        _ => false,
    }
}

pub fn pick(object: impl Js, names: &[&str]) -> Document {
    let object = object.to_object();
    let known = names.iter().filter_map(|name| {
        let value = object.prop(*name)?;
        Some((name.to_string(), value.clone()))
    });
    known.collect()
}

fn string(text: impl Js) -> String {
    match text.is_nullish() {
        true => String::new(),
        false => text.to_text(),
    }
}

fn first_symbol(text: &str) -> usize {
    let first = SYMBOL.search(text, 0);
    first
        .as_ref()
        .and_then(|first| first.group(0))
        .map_or(0, str::len)
}

pub fn truncate(text: impl Js, length: impl Js, omission: impl Js) -> String {
    let omission = omission.to_text();
    let text = string(text);
    let length = length.to_number().max(0.0) as usize;
    let symbols = all(&text, &*SYMBOL);
    if length >= symbols.len() {
        return text;
    }
    let kept = length.saturating_sub(all(&omission, &*SYMBOL).len());
    let kept = symbols.iter().take(kept);
    kept.filter_map(|symbol| symbol.group(0))
        .chain([omission.as_str()])
        .collect()
}

fn items(list: &impl Js) -> Vec<Value> {
    match list.view() {
        View::Object(object) => object.values().cloned().collect(),
        _ => list.list().cloned().unwrap_or_default(),
    }
}

pub fn compact(list: impl Js) -> Value {
    let items = list.list().into_iter().flatten();
    items.filter(|item| item.is_truthy()).cloned().collect()
}

pub fn chunk(list: impl Js, size: impl Js) -> Value {
    let size = size.to_number().max(0.0) as usize;
    match (list.list(), size) {
        (None, _) | (_, 0) => Value::Array(Vec::new()),
        (Some(items), size) => items.chunks(size).map(<[Value]>::to_vec).collect(),
    }
}

fn unique(list: impl Js, key: impl Fn(&Value) -> Option<Value>) -> Value {
    let mut known: Vec<Option<Value>> = Vec::new();
    let mut items = list.list().cloned().unwrap_or_default();
    items.retain(|item| {
        let key = key(item);
        let is_object = matches!(key, Some(Value::Array(_) | Value::Object(_)));
        let is_new = is_object || !known.iter().any(|known| known.is(&key));
        if is_new {
            known.push(key);
        }
        is_new
    });
    items.into()
}

pub fn uniq(list: impl Js) -> Value {
    unique(list, |item| Some(item.clone()))
}

pub fn uniq_by(list: impl Js, path: &str) -> Value {
    unique(list, |item| get(item, path).cloned())
}

pub fn key_by(list: impl Js, path: &str) -> Document {
    let mut groups = Document::new();
    for item in items(&list) {
        put(&mut groups, &get(&item, path).to_text(), item);
    }
    groups
}

pub fn group_by(list: impl Js, path: &str) -> Document {
    let mut groups = Document::new();
    for item in items(&list) {
        let group = groups.entry(get(&item, path).to_text());
        let group = group.or_insert_with(|| Value::Array(Vec::new()));
        if let Some(group) = group.as_array_mut() {
            group.push(item);
        }
    }
    groups
}

pub fn sum_by(list: impl Js, path: &str) -> Option<Value> {
    let items = list.list().filter(|items| !items.is_empty());
    let Some(items) = items else {
        return Some(0.into());
    };
    let numbers = items.iter().filter_map(|item| get(item, path));
    numbers.cloned().reduce(add)
}

pub fn sort_by(list: impl Js, paths: &[&str]) -> Value {
    order_by(list, paths, &[])
}

pub fn order_by(list: impl Js, paths: &[&str], orders: &[&str]) -> Value {
    let mut items = items(&list);
    let compare = |one: &Value, two: &Value| {
        let compared = paths.iter().enumerate().map(|(at, path)| {
            let order = ascending(get(one, *path), get(two, *path));
            match orders.get(at) {
                Some(&"desc") => -order,
                _ => order,
            }
        });
        let mut compared = compared.filter(|order| *order != 0.0);
        compared.next().unwrap_or_default()
    };
    sort(&mut items, &compare);
    items.into()
}

fn ascending(one: Option<&Value>, two: Option<&Value>) -> f64 {
    let place = |value: Option<&Value>| match value {
        None => 2.0,
        Some(Value::Null) => 1.0,
        Some(_) => 0.0,
    };
    let places = place(one) - place(two);
    match one.order(two) {
        _ if places != 0.0 || one.is_nullish() => places,
        Some(Ordering::Less) => -1.0,
        Some(Ordering::Greater) => 1.0,
        _ => 0.0,
    }
}

pub fn deburr(text: impl Js) -> String {
    let text = string(text);
    let mut plain = String::new();
    for letter in text.chars() {
        match LETTERS.iter().find(|(_, own)| own.contains(letter)) {
            Some((by, _)) => plain.push_str(by),
            None if is_mark(letter) => {}
            None => plain.push(letter),
        }
    }
    plain
}

fn is_mark(letter: char) -> bool {
    matches!(letter, '\u{300}'..='\u{36f}' | '\u{fe20}'..='\u{fe2f}' | '\u{20d0}'..='\u{20ff}')
}

pub fn words(text: impl Js) -> Value {
    let found = all(&string(text), &*WORD);
    found.iter().map(|word| word.group(0).to_text()).collect()
}

fn joined(text: impl Js, between: &str, change: impl Fn(usize, &str) -> String) -> String {
    let text = deburr(text).replace(['\'', '\u{2019}'], "");
    let words = all(&text, &*WORD);
    let words = words.iter().enumerate();
    let words: Vec<String> = words
        .map(|(at, word)| change(at, word.group(0).unwrap_or_default()))
        .collect();
    words.join(between)
}

pub fn kebab_case(text: impl Js) -> String {
    joined(text, "-", |_, word| word.to_lowercase())
}

pub fn snake_case(text: impl Js) -> String {
    joined(text, "_", |_, word| word.to_lowercase())
}

pub fn start_case(text: impl Js) -> String {
    joined(text, " ", |_, word| upper_first(word))
}

pub fn camel_case(text: impl Js) -> String {
    joined(text, "", |at, word| match at {
        0 => word.to_lowercase(),
        _ => capitalize(word),
    })
}

pub fn capitalize(text: impl Js) -> String {
    upper_first(string(text).to_lowercase())
}

pub fn upper_first(text: impl Js) -> String {
    let text = string(text);
    let (first, rest) = text.split_at(first_symbol(&text));
    first.to_uppercase() + rest
}

pub fn lower_first(text: impl Js) -> String {
    let text = string(text);
    let (first, rest) = text.split_at(first_symbol(&text));
    first.to_lowercase() + rest
}
