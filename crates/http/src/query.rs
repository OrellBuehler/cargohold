use std::collections::BTreeMap;

use cargohold_contracts::{Document, Value};
use indexmap::IndexMap;

const MAX_PARAMETERS: usize = 1000;
const MAX_INDEX: usize = 1000;
const MAX_DEPTH: usize = 10;

enum Node {
    Text(String),
    True,
    List(BTreeMap<usize, Node>),
    Object(IndexMap<String, Node>),
}

use Node::{List, Object, Text, True};

pub(crate) fn decode(text: &str) -> String {
    try_decode(text).unwrap_or_else(|| text.into())
}

pub(crate) fn try_decode(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut decoded = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        decoded.push(match byte {
            b'%' => {
                let mut digit = || char::from(bytes.next()?).to_digit(16);
                u8::try_from(digit()? * 16 + digit()?).ok()?
            }
            byte => byte,
        });
    }
    String::from_utf8(decoded).ok()
}

pub fn parse_query(query: &str) -> Document {
    let mut values = IndexMap::<String, Node>::new();
    for pair in query.split('&').take(MAX_PARAMETERS) {
        let equals = match pair.find("]=") {
            Some(bracket) => Some(bracket + 1),
            None => pair.find('='),
        };
        let (name, value) = match equals {
            Some(equals) => (&pair[..equals], &pair[equals + 1..]),
            None => (pair, ""),
        };
        let name = decode(&name.replace('+', " "));
        let value = Text(decode(&value.replace('+', " ")));
        let value = match values.shift_remove_full(&name) {
            Some((index, _, existing)) => {
                let combined = concat(existing, value);
                values.shift_insert(index, name, combined);
                continue;
            }
            None => value,
        };
        values.insert(name, value);
    }
    let mut root = Object(IndexMap::new());
    for (name, value) in values.into_iter().filter(|(name, _)| !name.is_empty()) {
        root = merge(root, nest(&name, value));
    }
    match to_json(root) {
        Value::Object(root) => root,
        _ => Document::new(),
    }
}

fn nest(name: &str, value: Node) -> Node {
    let mut groups = Vec::new();
    let mut start = None;
    for (index, character) in name.char_indices() {
        match (character, start) {
            ('[', _) => start = Some(index),
            (']', Some(opened)) => {
                groups.push(opened..index + 1);
                start = None;
            }
            _ => {}
        }
    }

    let parent = &name[..groups.first().map_or(name.len(), |group| group.start)];
    let rest = groups
        .get(MAX_DEPTH)
        .map(|group| format!("[{}]", &name[group.start..]));
    let keys = groups
        .iter()
        .take(MAX_DEPTH)
        .map(|group| &name[group.clone()])
        .chain(rest.as_deref())
        .rev();
    let mut node = value;
    for key in keys {
        let inner = &key[1..key.len() - 1];
        let index = inner
            .parse::<usize>()
            .ok()
            .filter(|index| *index <= MAX_INDEX && index.to_string() == inner);
        node = match (index, node) {
            (_, Text(text)) if inner.is_empty() && text.is_empty() => List(BTreeMap::new()),
            (_, List(items)) if inner.is_empty() => List(items),
            (_, node) if inner.is_empty() => List(BTreeMap::from([(0, node)])),
            (Some(index), node) => List(BTreeMap::from([(index, node)])),
            (None, node) => Object(IndexMap::from([(inner.into(), node)])),
        };
    }
    if parent.is_empty() {
        return node;
    }
    Object(IndexMap::from([(parent.into(), node)]))
}

fn next_index(items: &BTreeMap<usize, Node>) -> usize {
    items.last_key_value().map_or(0, |(last, _)| last + 1)
}

fn concat(first: Node, second: Node) -> Node {
    let mut items = match first {
        List(items) => items,
        node => BTreeMap::from([(0, node)]),
    };
    let start = next_index(&items);
    match second {
        List(more) => items.extend(more.into_iter().map(|(index, node)| (start + index, node))),
        node => {
            items.insert(start, node);
        }
    }
    List(items)
}

fn merge(target: Node, source: Node) -> Node {
    match (target, source) {
        (target, Text(text)) if text.is_empty() => target,
        (Object(mut target), Text(text)) => {
            target.insert(text, True);
            Object(target)
        }
        (target @ (Text(_) | True), source) | (target, source @ (Text(_) | True)) => {
            concat(target, source)
        }
        (List(mut target), List(source)) => {
            for (index, item) in source {
                match target.remove(&index) {
                    Some(own @ (List(_) | Object(_))) if matches!(item, List(_) | Object(_)) => {
                        target.insert(index, merge(own, item));
                    }
                    Some(own) => {
                        target.insert(index, own);
                        target.insert(next_index(&target), item);
                    }
                    None => {
                        target.insert(index, item);
                    }
                }
            }
            List(target)
        }
        (target, source) => {
            let mut target = entries(target);
            for (key, node) in entries(source) {
                let node = match target.get_mut(&key) {
                    Some(own) => {
                        let own = std::mem::replace(own, True);
                        merge(own, node)
                    }
                    None => node,
                };
                target.insert(key, node);
            }
            Object(target)
        }
    }
}

fn entries(node: Node) -> IndexMap<String, Node> {
    match node {
        Object(object) => object,
        List(items) => items
            .into_iter()
            .map(|(index, node)| (index.to_string(), node))
            .collect(),
        Text(_) | True => IndexMap::new(),
    }
}

fn to_json(node: Node) -> Value {
    match node {
        Text(text) => text.into(),
        True => true.into(),
        List(items) => items.into_values().map(to_json).collect(),
        Object(object) => object
            .into_iter()
            .map(|(key, node)| (key, to_json(node)))
            .collect(),
    }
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
            (
                "a=%zz%C3%A9&b=%C3%A9",
                json!({ "a": "%zz%C3%A9", "b": "é" }),
            ),
            ("a[]=", json!({ "a": [] })),
            ("a[]=&a[]=1", json!({ "a": ["", "1"] })),
            ("a[1]=x&a[5]=y&a[0]=z", json!({ "a": ["z", "x", "y"] })),
            (
                "a[0]=x&a[2000]=y",
                json!({ "a": { "0": "x", "2000": "y" } }),
            ),
            ("a[01]=x", json!({ "a": { "01": "x" } })),
            ("a=1&a[b]=2", json!({ "a": ["1", { "b": "2" }] })),
            ("a[b]=1&a=2", json!({ "a": { "b": "1", "2": true } })),
            ("a[b]=1&a=", json!({ "a": { "b": "1" } })),
            ("a[]=1&a[b]=2", json!({ "a": { "0": "1", "b": "2" } })),
            (
                "a[0][b]=1&a[0][c]=2&a[]=3",
                json!({ "a": [{ "b": "1", "c": "2" }, "3"] }),
            ),
            ("a[b]c[d]e=1", json!({ "a": { "b": { "d": "1" } } })),
            ("a[b[c]]=1", json!({ "a[b": { "c": "1" } })),
            ("[a]=1&=2&[]=3", json!({ "a": "1", "0": "3" })),
            ("a[b=c]=d=e", json!({ "a": { "b=c": "d=e" } })),
            (
                "a[1][2][3][4][5][6][7][8][9][x][y][z]=1",
                json!({ "a": [[[[[[[[[{ "x": { "[y][z]": "1" } }]]]]]]]]] }),
            ),
            ("", json!({})),
        ] {
            assert_eq!(Value::Object(parse_query(query)), expected, "{query}");
        }
        let many = "a=1&".repeat(100_000);
        assert_eq!(parse_query(&many)["a"].as_array().unwrap().len(), 1000);
        let deep = format!("a{}=1", "[b]".repeat(100_000));
        assert_eq!(parse_query(&deep).len(), 1);
    }
}
