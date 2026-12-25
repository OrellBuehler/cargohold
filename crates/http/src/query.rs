use cargohold_contracts::{Document, Value};

const MAX_DEPTH: usize = 10;

pub(crate) fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let code = (bytes[index] == b'%')
            .then(|| bytes.get(index + 1..index + 3))
            .flatten()
            .filter(|digits| digits.iter().all(u8::is_ascii_hexdigit))
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match code {
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

pub fn parse_query(query: &str) -> Document {
    let mut root = Document::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let pair = pair.replace('+', " ");
        let (name, value) = pair.split_once('=').unwrap_or((&pair, ""));
        let name = decode(name);
        let keys = split_name(&name);
        if let Some((first, rest)) = keys.split_first() {
            insert(&mut root, first, rest, decode(value));
        }
    }
    root.into_iter()
        .map(|(key, value)| (key, with_lists(value)))
        .collect()
}

fn split_name(name: &str) -> Vec<&str> {
    let start = name.find('[').filter(|start| *start > 0);
    let Some(start) = start else {
        return vec![name];
    };
    let mut keys = vec![&name[..start]];
    let mut rest = &name[start..];
    while let Some(inner) = rest.strip_prefix('[') {
        let Some(end) = inner.find(']').filter(|_| keys.len() <= MAX_DEPTH) else {
            break;
        };
        keys.push(&inner[..end]);
        rest = &inner[end + 1..];
    }
    if !rest.is_empty() {
        keys.push(rest);
    }
    keys
}

fn insert(parent: &mut Document, key: &str, rest: &[&str], value: String) {
    let key = if key.is_empty() {
        parent.len().to_string()
    } else {
        key.to_string()
    };
    let slot = parent.entry(key).or_insert(Value::Null);
    match rest.split_first() {
        Some((next, rest)) => {
            if !slot.is_object() {
                *slot = Value::Object(Document::new());
            }
            if let Value::Object(child) = slot {
                insert(child, next, rest, value);
            }
        }
        None => match slot {
            Value::Null => *slot = value.into(),
            Value::Array(values) => values.push(value.into()),
            _ => *slot = Value::Array(vec![slot.take(), value.into()]),
        },
    }
}

fn with_lists(value: Value) -> Value {
    let Value::Object(object) = value else {
        return value;
    };
    let is_list = !object.is_empty() && object.keys().all(|key| key.parse::<u16>().is_ok());
    if is_list {
        let mut items: Vec<_> = object
            .into_iter()
            .map(|(key, value)| (key.parse::<u16>().unwrap_or_default(), with_lists(value)))
            .collect();
        items.sort_by_key(|(index, _)| *index);
        return items.into_iter().map(|(_, value)| value).collect();
    }
    Value::Object(
        object
            .into_iter()
            .map(|(key, value)| (key, with_lists(value)))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    #[test]
    fn queries_match_payload() {
        for (query, expected) in [
            ("limit=2&page=1", json!({ "limit": "2", "page": "1" })),
            (
                "where[title][equals]=a+b%26c&sort=-title",
                json!({ "where": { "title": { "equals": "a b&c" } }, "sort": "-title" }),
            ),
            (
                "where%5Bor%5D%5B0%5D%5Btitle%5D%5Blike%5D=x&where[or][1][id][in][]=1&where[or][1][id][in][]=2",
                json!({ "where": { "or": [
                    { "title": { "like": "x" } },
                    { "id": { "in": ["1", "2"] } },
                ] } }),
            ),
            ("a=1&a=2&b", json!({ "a": ["1", "2"], "b": "" })),
            ("a=%zz%C3%A9", json!({ "a": "%zz\u{e9}" })),
            ("", json!({})),
        ] {
            assert_eq!(Value::Object(parse_query(query)), expected, "{query}");
        }
        let deep = format!("a{}=1", "[b]".repeat(100_000));
        assert_eq!(parse_query(&deep).len(), 1);
    }
}
