use cargohold_contracts::{Error, Result, Value};

const AROUND: usize = 10;

pub fn json_of(bytes: &[u8]) -> Result<Value> {
    serde_json::from_slice(bytes).map_err(|error| {
        let text = String::from_utf8_lossy(bytes);
        Error::internal(message(&text, &error)).with_name("SyntaxError")
    })
}

fn message(text: &str, error: &serde_json::Error) -> String {
    let before = text.split_inclusive('\n').take(error.line() - 1);
    let start = before.map(str::len).sum::<usize>();
    let end = text.ceil_char_boundary(start + error.column());
    let at = match error.is_eof() {
        true => text.len(),
        false => text[..end]
            .char_indices()
            .next_back()
            .map_or(0, |(at, _)| at),
    };
    let own = error.to_string();
    let own = own.split(" at line ").next().unwrap_or_default();
    let last = text[..at].trim_end().chars().next_back();
    let expected = match (own, last) {
        ("EOF while parsing a string", _) => "Unterminated string",
        ("EOF while parsing an object" | "key must be a string", Some('{')) => {
            "Expected property name or '}'"
        }
        ("EOF while parsing an object" | "key must be a string" | "trailing comma", Some(',')) => {
            match text[at..].starts_with(']') {
                true => return token(text, at),
                false => "Expected double-quoted property name",
            }
        }
        ("EOF while parsing a value", Some(',')) if is_in_object(&text[..at]) => {
            "Expected double-quoted property name"
        }
        ("EOF while parsing a list", Some('[')) => return "Unexpected end of JSON input".into(),
        ("EOF while parsing a list" | "expected `,` or `]`", _) => {
            "Expected ',' or ']' after array element"
        }
        ("EOF while parsing an object", Some('"')) if is_key(&text[..at]) => {
            "Expected ':' after property name"
        }
        ("EOF while parsing an object" | "expected `,` or `}`", _) => {
            "Expected ',' or '}' after property value"
        }
        ("expected `:`", _) => "Expected ':' after property name",
        ("trailing characters", _) => "Unexpected non-whitespace character after JSON",
        _ if error.is_eof() => return "Unexpected end of JSON input".into(),
        _ if text == "undefined" => return "\"undefined\" is not valid JSON".into(),
        _ => return token(text, at),
    };
    let line = text[..at].rsplit('\n').next().unwrap_or_default();
    let place = format!(
        "{} (line {} column {})",
        length(&text[..at]),
        text[..at].matches('\n').count() + 1,
        length(line) + 1
    );
    match own {
        "trailing characters" => format!("{expected} at position {place}"),
        _ => format!("{expected} in JSON at position {place}"),
    }
}

fn is_in_object(text: &str) -> bool {
    let mut open = Vec::new();
    let (mut is_in_text, mut is_escaped) = (false, false);
    for own in text.chars() {
        match own {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '"' => is_in_text = !is_in_text,
            _ if is_in_text => {}
            '[' | '{' => open.push(own),
            ']' | '}' => {
                open.pop();
            }
            _ => {}
        }
    }
    open.last() == Some(&'{')
}

fn is_key(text: &str) -> bool {
    let start = text.trim_end().trim_end_matches('"').rfind('"');
    let before = start.and_then(|start| text[..start].trim_end().chars().next_back());
    matches!(before, Some('{' | ','))
}

fn length(text: &str) -> usize {
    text.encode_utf16().count()
}

fn token(text: &str, at: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let place = length(&text[..at]);
    let token = text[at..].chars().next().unwrap_or_default();
    let part = |from: usize, until: usize| String::from_utf16_lossy(&units[from..until]);
    let end = units.len();
    let context = match place {
        _ if end <= 2 * AROUND => format!("\"{text}\""),
        _ if place < AROUND => format!("\"{}\"...", part(0, place + AROUND)),
        _ if place >= end - AROUND => format!("...\"{}\"", part(place - AROUND, end)),
        _ => format!("...\"{}\"...", part(place - AROUND, place + AROUND)),
    };
    format!("Unexpected token '{token}', {context} is not valid JSON")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_of_json_are_those_of_node() {
        let known = [
            ("", "Unexpected end of JSON input"),
            (" \n", "Unexpected end of JSON input"),
            ("{\"a\":", "Unexpected end of JSON input"),
            (
                "{\"a\"",
                "Expected ':' after property name in JSON at position 4 (line 1 column 5)",
            ),
            (
                "\"abc",
                "Unterminated string in JSON at position 4 (line 1 column 5)",
            ),
            ("abc", "Unexpected token 'a', \"abc\" is not valid JSON"),
            (
                "{\"a\":x}",
                "Unexpected token 'x', \"{\"a\":x}\" is not valid JSON",
            ),
            (
                "[1,2",
                "Expected ',' or ']' after array element in JSON at position 4 (line 1 column 5)",
            ),
            ("[1,", "Unexpected end of JSON input"),
            ("[", "Unexpected end of JSON input"),
            (
                "{",
                "Expected property name or '}' in JSON at position 1 (line 1 column 2)",
            ),
            (
                "{\"a\":1",
                "Expected ',' or '}' after property value in JSON at position 6 (line 1 column 7)",
            ),
            (
                "{\"a\":1,",
                "Expected double-quoted property name in JSON at position 7 (line 1 column 8)",
            ),
            (
                "{\"a\":1,}",
                "Expected double-quoted property name in JSON at position 7 (line 1 column 8)",
            ),
            ("[1,]", "Unexpected token ']', \"[1,]\" is not valid JSON"),
            (
                "hello world this is a long text",
                "Unexpected token 'h', \"hello worl\"... is not valid JSON",
            ),
            (
                "{\"a\":1,\"bbbbbbbbbbbbbbbb\":x,\"cccccccccccccccc\":1}",
                "Unexpected token 'x', ...\"bbbbbbbb\":x,\"ccccccc\"... is not valid JSON",
            ),
            (
                "{\"a\":1} x",
                "Unexpected non-whitespace character after JSON at position 8 (line 1 column 9)",
            ),
            ("undefined", "\"undefined\" is not valid JSON"),
            (
                "{a:1}",
                "Expected property name or '}' in JSON at position 1 (line 1 column 2)",
            ),
            (
                "{'a':1}",
                "Expected property name or '}' in JSON at position 1 (line 1 column 2)",
            ),
            (
                "[1 2]",
                "Expected ',' or ']' after array element in JSON at position 3 (line 1 column 4)",
            ),
            (
                "{\"a\" 1}",
                "Expected ':' after property name in JSON at position 5 (line 1 column 6)",
            ),
            (
                "{\"a\":1 \"b\":2}",
                "Expected ',' or '}' after property value in JSON at position 7 (line 1 column 8)",
            ),
            (
                "{\"aaaaaaaaaaaaaaaaaaaaaaaaaaaa\":x}",
                "Unexpected token 'x', ...\"aaaaaaaa\":x}\" is not valid JSON",
            ),
            (
                "[\n  1,\n  ü\n]",
                "Unexpected token 'ü', \"[\n  1,\n  ü\n]\" is not valid JSON",
            ),
            (
                "{\n  \"a\": 1\n  \"b\"}",
                "Expected ',' or '}' after property value in JSON at position 13 (line 3 column 3)",
            ),
            (
                "<html>",
                "Unexpected token '<', \"<html>\" is not valid JSON",
            ),
            (
                "[\"🙂\", x]",
                "Unexpected token 'x', \"[\"🙂\", x]\" is not valid JSON",
            ),
            (
                "{\"a\":[1,2}",
                "Expected ',' or ']' after array element in JSON at position 9 (line 1 column 10)",
            ),
        ];
        for (text, message) in known {
            let error = json_of(text.as_bytes()).err();
            let own = error.map(|error| error.message.clone());
            assert_eq!(own.as_deref(), Some(message), "{text}");
        }
    }
}
