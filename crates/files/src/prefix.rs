use cargohold_contracts::Value;
use percent_encoding::percent_decode_str;

fn is_encoded(text: &str) -> bool {
    text.as_bytes()
        .windows(3)
        .any(|part| part[0] == b'%' && part[1].is_ascii_hexdigit() && part[2].is_ascii_hexdigit())
}

fn has_broken_encoding(text: &str) -> bool {
    let mut parts = text.split('%').skip(1);
    parts.any(|part| {
        let code = part.as_bytes().get(..2);
        !code.is_some_and(|code| code.iter().all(u8::is_ascii_hexdigit))
    })
}

pub fn sanitize_prefix(prefix: &str) -> String {
    let decoded = percent_decode_str(prefix).decode_utf8();
    let Some(decoded) = decoded.ok().filter(|_| !has_broken_encoding(prefix)) else {
        return String::new();
    };
    if is_encoded(&decoded) {
        return String::new();
    }
    let is_control = |char: char| matches!(char, '\0'..='\x1f' | '\u{80}'..='\u{9f}');
    let cleaned = decoded.replace('\\', "/").replace(is_control, "");
    let segments = cleaned.split('/');
    let segments: Vec<_> = segments
        .filter(|segment| !["", ".", ".."].contains(segment))
        .collect();
    segments.join("/")
}

pub fn join(parts: &[&str]) -> String {
    let parts: Vec<_> = parts
        .iter()
        .copied()
        .filter(|part| !part.is_empty())
        .collect();
    parts.join("/")
}

pub(crate) fn is_supplied(value: Option<&Value>, stored: Option<&Value>) -> bool {
    let stored = stored.and_then(Value::as_str).unwrap_or_default();
    let value = value.and_then(Value::as_str);
    value.is_some_and(|value| value != stored)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_stay_inside_their_folder() {
        for (prefix, expected) in [
            ("a/b", "a/b"),
            ("/a//b/", "a/b"),
            ("../a/./b/..", "a/b"),
            ("a\\..\\b", "a/b"),
            ("a%2F..%2Fb", "a/b"),
            ("a%252Fb", ""),
            ("100%", ""),
            ("a%zzb", ""),
            ("a\0b\u{85}c", "abc"),
        ] {
            assert_eq!(sanitize_prefix(prefix), expected, "{prefix}");
        }
    }
}
