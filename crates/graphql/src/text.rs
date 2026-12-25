use std::cmp::Ordering;

use cargohold_contracts::{Value, js_number_to_string};
use indexmap::IndexMap;

const MAX_SUGGESTIONS: usize = 5;
const MAX_ITEMS: usize = 10;
const MAX_INSPECT_DEPTH: usize = 2;

pub fn did_you_mean<T: AsRef<str>>(prefix: Option<&str>, suggestions: &[T]) -> String {
    let quoted: Vec<String> = suggestions
        .iter()
        .take(MAX_SUGGESTIONS)
        .map(|suggestion| format!("\"{}\"", suggestion.as_ref()))
        .collect();
    let list = match quoted.as_slice() {
        [] => return String::new(),
        [only] => only.clone(),
        [one, two] => format!("{one} or {two}"),
        [first @ .., last] => format!("{}, or {last}", first.join(", ")),
    };
    let prefix = prefix
        .map(|prefix| format!("{prefix} "))
        .unwrap_or_default();
    format!(" Did you mean {prefix}{list}?")
}

pub fn suggestions<'a>(input: &str, options: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let threshold = input.encode_utf16().count() * 2 / 5 + 1;
    let mut by_distance: IndexMap<&str, usize> = IndexMap::new();
    for option in options {
        if let Some(distance) = distance(input, option, threshold) {
            by_distance.insert(option, distance);
        }
    }
    let mut found: Vec<(&str, usize)> = by_distance.into_iter().collect();
    found.sort_by(|one, two| {
        one.1
            .cmp(&two.1)
            .then_with(|| natural_compare(one.0, two.0))
    });
    found.into_iter().map(|(option, _)| option).collect()
}

fn distance(input: &str, option: &str, threshold: usize) -> Option<usize> {
    if input == option {
        return Some(0);
    }
    let (input, option) = (input.to_lowercase(), option.to_lowercase());
    if input == option {
        return Some(1);
    }
    let mut long: Vec<u16> = option.encode_utf16().collect();
    let mut short: Vec<u16> = input.encode_utf16().collect();
    if long.len() < short.len() {
        std::mem::swap(&mut long, &mut short);
    }
    if long.len() - short.len() > threshold {
        return None;
    }
    let mut before_last = vec![0; short.len() + 1];
    let mut last: Vec<usize> = (0..=short.len()).collect();
    for i in 1..=long.len() {
        let mut current = vec![i; short.len() + 1];
        let mut smallest = i;
        for j in 1..=short.len() {
            let cost = usize::from(long[i - 1] != short[j - 1]);
            let mut cell = (last[j] + 1)
                .min(current[j - 1] + 1)
                .min(last[j - 1] + cost);
            if i > 1 && j > 1 && long[i - 1] == short[j - 2] && long[i - 2] == short[j - 1] {
                cell = cell.min(before_last[j - 2] + 1);
            }
            smallest = smallest.min(cell);
            current[j] = cell;
        }
        if smallest > threshold {
            return None;
        }
        before_last = std::mem::replace(&mut last, current);
    }
    let distance = last[short.len()];
    (distance <= threshold).then_some(distance)
}

pub fn natural_compare(one: &str, two: &str) -> Ordering {
    let one: Vec<u16> = one.encode_utf16().collect();
    let two: Vec<u16> = two.encode_utf16().collect();
    let is_digit = |unit: u16| (48..58).contains(&unit);
    let (mut i, mut j) = (0, 0);
    let number = |text: &[u16], index: &mut usize| {
        let mut number = 0.0_f64;
        while let Some(&unit) = text.get(*index) {
            if !is_digit(unit) {
                break;
            }
            number = number * 10.0 + f64::from(unit - 48);
            *index += 1;
            if number == 0.0 {
                break;
            }
        }
        number
    };
    while i < one.len() && j < two.len() {
        let order = if is_digit(one[i]) && is_digit(two[j]) {
            number(&one, &mut i).total_cmp(&number(&two, &mut j))
        } else {
            i += 1;
            j += 1;
            one[i - 1].cmp(&two[j - 1])
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    one.len().cmp(&two.len())
}

pub fn inspect(value: &Value) -> String {
    inspect_at(value, 0)
}

fn inspect_at(value: &Value, depth: usize) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(value) => value.to_string(),
        Value::Number(number) => js_number_to_string(number.as_f64().unwrap_or(f64::NAN)),
        Value::String(text) => cargohold_contracts::json!(text).to_string(),
        Value::Array(items) if items.is_empty() => "[]".into(),
        Value::Array(_) if depth >= MAX_INSPECT_DEPTH => "[Array]".into(),
        Value::Array(items) => {
            let mut parts: Vec<String> = items
                .iter()
                .take(MAX_ITEMS)
                .map(|item| inspect_at(item, depth + 1))
                .collect();
            match items.len().saturating_sub(MAX_ITEMS) {
                0 => {}
                1 => parts.push("... 1 more item".into()),
                more => parts.push(format!("... {more} more items")),
            }
            format!("[{}]", parts.join(", "))
        }
        Value::Object(object) if object.is_empty() => "{}".into(),
        Value::Object(_) if depth >= MAX_INSPECT_DEPTH => "[Object]".into(),
        Value::Object(object) => {
            let parts: Vec<String> = object
                .iter()
                .map(|(key, value)| format!("{key}: {}", inspect_at(value, depth + 1)))
                .collect();
            format!("{{ {} }}", parts.join(", "))
        }
    }
}
