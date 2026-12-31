use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

use serde_json::Value;

use crate::Result;

const MAX_PARTS: usize = 40;
const LINE: usize = 72;

const KEYWORDS: &[&str] = &[
    "Self", "abstract", "as", "async", "await", "become", "box", "break", "const", "continue",
    "crate", "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "gen", "if",
    "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub",
    "ref", "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

pub fn is_keyword(name: &str) -> bool {
    KEYWORDS.contains(&name)
}

pub fn snake(text: &str) -> String {
    let mut name = String::with_capacity(text.len() + 4);
    let mut previous = '_';
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        if !letter.is_ascii_alphanumeric() {
            if !name.ends_with('_') && !name.is_empty() {
                name.push('_');
            }
        } else {
            let is_plural = previous.is_ascii_uppercase() && {
                let mut rest = letters.clone();
                rest.next() == Some('s')
                    && !rest.next().is_some_and(|next| next.is_ascii_lowercase())
            };
            let starts_word = letter.is_ascii_uppercase()
                && !is_plural
                && (previous.is_ascii_lowercase()
                    || previous.is_ascii_digit()
                    || (previous.is_ascii_uppercase()
                        && letters.peek().is_some_and(char::is_ascii_lowercase)));
            if starts_word && !name.ends_with('_') && !name.is_empty() {
                name.push('_');
            }
            name.push(letter.to_ascii_lowercase());
        }
        previous = letter;
    }
    let name = name.trim_end_matches('_');
    if name.is_empty() || name.starts_with(|first: char| first.is_ascii_digit()) {
        format!("n{name}")
    } else {
        name.into()
    }
}

pub fn raw(text: &str) -> String {
    let is_plain = !text.contains(['"', '\\']);
    let is_unclear = |letter: char| letter.is_control() || is_invisible(letter);
    if is_plain || text.contains(is_unclear) || text.contains("\"#") {
        return quote(text);
    }
    match text.contains('"') {
        true => format!("r#\"{text}\"#"),
        false => format!("r\"{text}\""),
    }
}

pub fn with_raw_sql(code: &str) -> String {
    let mut output = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(at) = rest.find("sql(") {
        let (before, after) = rest.split_at(at + "sql(".len());
        output.push_str(before);
        rest = after;
        let start = after.len() - after.trim_start().len();
        if let Some((text, end)) = quoted(&after[start..])
            && text.contains(['"', '\n'])
            && !text.contains("\"#")
        {
            output.push_str(&format!("{}r#\"{text}\"#", &after[..start]));
            rest = &after[start + end..];
        }
    }
    output + rest
}

fn quoted(code: &str) -> Option<(String, usize)> {
    let mut text = String::new();
    let mut letters = code.char_indices().skip(1).peekable();
    if !code.starts_with('"') {
        return None;
    }
    while let Some((at, letter)) = letters.next() {
        match letter {
            '"' => return Some((text, at + 1)),
            '\\' => match letters.next()?.1 {
                'n' => text.push('\n'),
                't' => text.push('\t'),
                own @ ('"' | '\\') => text.push(own),
                '\n' => while letters.next_if(|(_, own)| own.is_whitespace()).is_some() {},
                _ => return None,
            },
            letter => text.push(letter),
        }
    }
    None
}

pub fn quote(text: &str) -> String {
    let mut output = String::from("\"");
    let mut width = 0;
    let is_long = text.chars().count() > LINE;
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            letter if letter.is_control() || is_invisible(letter) => {
                output.push_str(&format!("\\u{{{:x}}}", u32::from(letter)));
            }
            letter => output.push(letter),
        }
        width += 1;
        let can_break = letter == ' ' || letter == '\n';
        if is_long && can_break && width > LINE - 12 {
            match letters.peek() {
                Some(' ' | '\n' | '\t' | '\r') | None => {}
                Some(_) => {
                    output.push_str("\\\n");
                    width = 0;
                }
            }
        }
    }
    output.push('"');
    output
}

fn is_invisible(letter: char) -> bool {
    matches!(
        letter,
        '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'
    )
}

pub fn value_code(value: &Value) -> String {
    match value {
        Value::Array(items) if is_long(value) => {
            let items: Vec<String> = items.iter().map(value_code).collect();
            format!("Value::Array(vec![{}])", items.join(", "))
        }
        Value::Object(object) if is_long(value) => {
            let parts: String = object
                .iter()
                .map(|(key, value)| format!(".with({}, {})", quote(key), value_code(value)))
                .collect();
            format!("Value::from(Document::new(){parts})")
        }
        value => format!("json!({})", json(value)),
    }
}

fn is_long(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.len() > MAX_PARTS || items.iter().any(is_long),
        Value::Object(object) => object.len() > MAX_PARTS || object.values().any(is_long),
        _ => false,
    }
}

pub fn json(value: &Value) -> String {
    pretty(value, 0)
}

fn pretty(value: &Value, depth: usize) -> String {
    let short = compact(value);
    if short.len() + depth * 4 <= LINE && !short.contains('\n') {
        return short;
    }
    let indent = "    ".repeat(depth + 1);
    let end = "    ".repeat(depth);
    match value {
        Value::Array(items) if !items.is_empty() => {
            let items: String = items
                .iter()
                .map(|item| format!("{indent}{},\n", pretty(item, depth + 1)))
                .collect();
            format!("[\n{items}{end}]")
        }
        Value::Object(object) if !object.is_empty() => {
            let entries: String = object
                .iter()
                .map(|(key, value)| {
                    format!("{indent}{}: {},\n", quote(key), pretty(value, depth + 1))
                })
                .collect();
            format!("{{\n{entries}{end}}}")
        }
        _ => short,
    }
}

pub fn integer(value: &Value) -> String {
    match value.as_i64() {
        Some(number) if i32::try_from(number).is_err() => format!("{number}_i64"),
        _ => value.to_string(),
    }
}

fn compact(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(boolean) => boolean.to_string(),
        Value::Number(_) => integer(value),
        Value::String(text) => quote(text),
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(compact).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(object) if object.is_empty() => "{}".into(),
        Value::Object(object) => {
            let entries: Vec<String> = object
                .iter()
                .map(|(key, value)| format!("{}: {}", quote(key), compact(value)))
                .collect();
            format!("{{ {} }}", entries.join(", "))
        }
    }
}

pub fn without_texts(code: &str) -> String {
    let mut output = String::with_capacity(code.len());
    let mut at = 0;
    while let Some(letter) = code[at..].chars().next() {
        let rest = &code[at..];
        let length = match letter {
            '/' if rest.starts_with("//") => rest.find('\n').unwrap_or(rest.len()),
            '/' if rest.starts_with("/*") => rest.find("*/").map_or(rest.len(), |end| end + 2),
            '"' => text_length(rest),
            '\'' if rest[1..].starts_with('\\') => {
                let end = rest.char_indices().skip(3).find(|(_, own)| *own == '\'');
                end.map_or(rest.len(), |(end, _)| end + 1)
            }
            '\'' if rest.chars().nth(2) == Some('\'') => {
                rest.chars().take(3).map(char::len_utf8).sum()
            }
            letter if letter.is_alphanumeric() || letter == '_' => {
                let is_part = |own: char| own.is_alphanumeric() || own == '_';
                let word = &rest[..rest.find(|own| !is_part(own)).unwrap_or(rest.len())];
                let after = &rest[word.len()..];
                let marks = after.len() - after.trim_start_matches('#').len();
                let is_raw = matches!(word, "r" | "br" | "cr") && after[marks..].starts_with('"');
                if !is_raw {
                    output.push_str(word);
                    at += word.len();
                    continue;
                }
                let start = word.len() + marks + 1;
                let end = format!("\"{}", "#".repeat(marks));
                rest[start..]
                    .find(&end)
                    .map_or(rest.len(), |length| start + length + end.len())
            }
            letter => {
                output.push(letter);
                at += letter.len_utf8();
                continue;
            }
        };
        output.extend(
            rest[..length]
                .chars()
                .map(|own| if own == '\n' { own } else { ' ' }),
        );
        at += length;
    }
    output
}

fn text_length(code: &str) -> usize {
    let mut letters = code.char_indices().skip(1);
    while let Some((at, letter)) = letters.next() {
        match letter {
            '"' => return at + 1,
            '\\' => _ = letters.next(),
            _ => {}
        }
    }
    code.len()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token<'t> {
    pub text: &'t str,
    pub start: usize,
    pub before: Before,
    pub after: Option<char>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Before {
    Dot,
    Path,
    Function,
    Other,
}

pub fn names(code: &str) -> Vec<Token<'_>> {
    let bytes = code.as_bytes();
    let mut tokens: Vec<Token<'_>> = Vec::new();
    let mut at = 0;
    let mut before = Before::Other;
    while at < bytes.len() {
        let rest = &code[at..];
        if rest.starts_with("//") {
            at += rest.find('\n').unwrap_or(rest.len());
            continue;
        }
        if rest.starts_with("r#\"") {
            at += rest.find("\"#").map_or(rest.len(), |end| end + 2);
            before = Before::Other;
            continue;
        }
        let letter = bytes[at];
        match letter {
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at += 1;
                before = Before::Other;
            }
            b'\'' => {
                let is_letter =
                    bytes.get(at + 1) == Some(&b'\\') || bytes.get(at + 2) == Some(&b'\'');
                at += if is_letter {
                    1 + rest[1..].find('\'').map_or(1, |end| end + 1)
                } else {
                    1
                };
                before = Before::Other;
            }
            b'.' => {
                before = Before::Dot;
                at += 1;
            }
            b':' if rest.starts_with("::") => {
                before = Before::Path;
                at += 2;
            }
            letter if letter.is_ascii_alphabetic() || letter == b'_' => {
                let length = rest
                    .find(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
                    .unwrap_or(rest.len());
                let text = &rest[..length];
                tokens.push(Token {
                    text,
                    start: at,
                    before,
                    after: rest[length..].trim_start().chars().next(),
                });
                before = if text == "fn" {
                    Before::Function
                } else {
                    Before::Other
                };
                at += length;
            }
            letter if letter.is_ascii_digit() => {
                at += rest
                    .find(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
                    .unwrap_or(rest.len());
                before = Before::Other;
            }
            letter => {
                if !letter.is_ascii_whitespace() {
                    before = Before::Other;
                }
                at += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
    }
    tokens
}

pub fn format(root: &Path) -> Result<()> {
    let output = Command::new("rustfmt")
        .args(["--edition", "2024"])
        .arg(root)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("rustfmt could not be started: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "rustfmt failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(())
}

const MAX_WIDTH: usize = 100;

fn break_wide_objects(code: &str) -> String {
    let lines = code.lines().map(|line| {
        let broken = || {
            let (before, object) = line.split_once("document! { ")?;
            let (entries, after) = object.split_once(" }")?;
            let entries: Vec<&str> = entries.split(", \"").collect();
            let is_flat = !entries.iter().any(|entry| entry.contains(['{', '[']));
            is_flat.then(|| {
                format!(
                    "{before}document! {{\n{},\n}}{after}\n",
                    entries.join(",\n\"")
                )
            })
        };
        let is_wide = line.len() > MAX_WIDTH && !line.trim_start().starts_with("//");
        let broken = is_wide.then(broken).flatten();
        broken.unwrap_or_else(|| format!("{line}\n"))
    });
    lines.collect()
}

const WIDE: &str = "max_width=200,array_width=60,attr_fn_like_width=70,chain_width=60,\
    fn_call_width=60,single_line_if_else_max_width=50,single_line_let_else_max_width=50,\
    struct_lit_width=18,struct_variant_width=35";

pub fn format_wide_lines(path: &Path) -> Result<bool> {
    let text = fs::read_to_string(path)?;
    let code = break_wide_objects(&text);
    if !code.lines().any(|line| line.starts_with('.')) {
        if code != text {
            fs::write(path, &code)?;
        }
        return Ok(code != text);
    }
    let output = formatted_by(&["--config", WIDE], &code)?;
    if let Some(code) = &output {
        fs::write(path, code)?;
    }
    Ok(output.is_some())
}

fn formatted_by(options: &[&str], code: &str) -> Result<Option<String>> {
    let mut child = Command::new("rustfmt")
        .args(["--edition", "2024"])
        .args(options)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut input) = child.stdin.take() {
        input.write_all(code.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    let is_done = output.status.success();
    Ok(is_done.then(|| String::from_utf8_lossy(&output.stdout).into_owned()))
}

pub fn formatted(code: &str) -> String {
    if code.len() < 60 {
        return code.into();
    }
    let text = formatted_by(&[], &format!("fn code() {{\n{code}\n}}\n"));
    let lines = |text: String| {
        let inner = text.strip_prefix("fn code() {\n")?.strip_suffix("}\n")?;
        let lines = inner
            .lines()
            .map(|line| line.strip_prefix("    ").unwrap_or(line));
        Some(lines.collect::<Vec<_>>().join("\n"))
    };
    let text = text.ok().flatten().and_then(lines);
    text.unwrap_or_else(|| code.into())
}

pub fn align(code: &str) -> String {
    let mut output = String::with_capacity(code.len());
    let mut data: Vec<usize> = Vec::new();
    let mut is_string = false;
    for line in code.lines() {
        let trimmed = line.trim_start();
        let mut indent = line.len() - trimmed.len();
        if is_string {
            indent = data.last().map_or(8, |base| base + 4).max(8);
        } else if let Some(base) = data.last().copied() {
            let closes = trimmed.starts_with([']', '}', ')']);
            indent = if closes { base } else { base + 4 };
            indent += if trimmed.starts_with('.') { 4 } else { 0 };
            if closes {
                data.pop();
            }
        }
        if !trimmed.is_empty() {
            output.push_str(&" ".repeat(indent));
            output.push_str(trimmed);
        }
        output.push('\n');
        is_string = trimmed.ends_with('\\') && !trimmed.starts_with("//");
        let opens_data = (trimmed.contains("json!(") || trimmed.contains("document! "))
            && trimmed.ends_with(['{', '[']);
        let is_nested = !data.is_empty() && trimmed.ends_with(['{', '[', '(']);
        if opens_data || is_nested {
            data.push(indent);
        }
    }
    output
}

pub fn write(path: &Path, text: &str) -> Result<()> {
    if fs::read_to_string(path).is_ok_and(|existing| existing == text) {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    Ok(fs::write(path, text)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_become_snake_case() {
        for (name, expected) in [
            ("AfterRead", "after_read"),
            ("posts-with-fields", "posts_with_fields"),
            ("APIKeys", "api_keys"),
            ("customIDNumber", "custom_id_number"),
            ("_slug", "slug"),
            ("2fa", "n2fa"),
            ("group2Field", "group2_field"),
            ("--", "n"),
        ] {
            assert_eq!(snake(name), expected);
        }
    }

    #[test]
    fn strings_are_escaped_and_broken() {
        assert_eq!(quote("a \"b\"\n\\"), r#""a \"b\"\n\\""#);
        let long = "word ".repeat(40);
        let quoted = quote(&long);
        assert!(quoted.lines().all(|line| line.len() < 90));
        assert_eq!(quoted.replace("\\\n", "").trim_matches('"'), long);
    }

    #[test]
    fn json_is_broken_when_long() {
        assert_eq!(json(&json!({"a": [1, null]})), r#"{ "a": [1, null] }"#);
        let long = json(&json!({"a": "x".repeat(50), "b": "y".repeat(50)}));
        assert_eq!(long.lines().count(), 4);
    }

    #[test]
    fn names_skip_strings_and_comments() {
        let found: Vec<_> = names("// Foo\nfn text() -> Bar { \"Baz\"; a.b(); C::D('x', &'a e) }")
            .into_iter()
            .filter(|token| token.before == Before::Other)
            .map(|token| token.text)
            .collect();
        assert_eq!(found, ["fn", "Bar", "a", "C", "a", "e"]);
    }
}
