use cargohold_contracts::{Document, Error, Result, Value};
use cargohold_fields::js::{to_json_text, to_text};
use regress::Regex;

use super::{
    pattern::{FRONTMATTER, compile, find},
    tree::{is_space, whole},
};
use crate::feature::wrong;

pub(super) fn tag_start(name: &str) -> Result<Regex> {
    compile(&format!("<{}(?=\\s|>|$)", regress::escape(name)), "i")
}

#[derive(Debug)]
pub(super) struct Tag {
    pub props: String,
    pub content: String,
    pub last_line: usize,
    pub end: usize,
    pub after: String,
}

pub(super) fn read_tag<L: AsRef<str>>(lines: &[L], start: usize) -> Result<Tag> {
    let mut props = String::new();
    let mut content = String::new();
    let mut is_inside = false;
    let mut depth = 0;
    let mut brackets = 0;
    let mut quote = None;
    let mut ticks = 0;
    let trim_line = |content: &mut String| {
        if content.ends_with('\n') {
            content.pop();
        }
    };

    for (index, line) in lines.iter().enumerate() {
        let line = line.as_ref();
        let from = if index == 0 { start } else { 0 };
        let finish = |props: String, content: String, end: usize| {
            let length = line[..end].chars().count();
            Tag {
                props,
                content,
                last_line: index,
                end,
                after: line.trim_matches(is_space).chars().skip(length).collect(),
            }
        };
        for (at, char) in line[from..].char_indices() {
            let at = from + at;
            let next = line[at + char.len_utf8()..].chars().next();
            if is_inside {
                if char == '`' {
                    ticks += 1;
                }
                if ticks % 2 == 0 {
                    match (char, next) {
                        ('<', Some('/')) => {
                            depth -= 1;
                            if depth < 0 {
                                trim_line(&mut content);
                                let end = line[at..].find('>').map_or(0, |end| at + end + 1);
                                return Ok(finish(props, content, end));
                            }
                        }
                        ('/', Some('>')) => {
                            depth -= 1;
                            if depth < 0 {
                                trim_line(&mut content);
                                return Ok(finish(props, content, at + 2));
                            }
                        }
                        ('<', _) => depth += 1,
                        _ => {}
                    }
                }
                content.push(char);
                continue;
            }
            match char {
                '{' if quote.is_none() => brackets += 1,
                '}' if quote.is_none() => brackets -= 1,
                '"' | '\'' if quote.is_none() => quote = Some(char),
                _ if quote == Some(char) => quote = None,
                _ => {}
            }
            if brackets == 0 && quote.is_none() {
                if char == '/' && next == Some('>') {
                    return Ok(finish(props, content, at + 2));
                }
                if char == '>' {
                    is_inside = true;
                    continue;
                }
            }
            props.push(char);
        }
        if !is_inside {
            props.push('\n');
        } else if index > 0 && !content.is_empty() {
            content.push('\n');
        }
    }
    Err(Error::internal(format!(
        "End match not found for lines {}",
        lines
            .iter()
            .map(AsRef::as_ref)
            .collect::<Vec<_>>()
            .join("\n")
    )))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsxTag {
    pub content: String,
    pub props_string: String,
}

pub fn collect_top_level_jsx_in_lines(lines: &[String], name: &str) -> Result<Vec<JsxTag>> {
    let start = tag_start(name)?;
    let mut found = Vec::new();
    let mut index = 0;
    while let Some(line) = lines.get(index) {
        if let Some(opening) = find(&start, line) {
            let tag = read_tag(&lines[index..], opening.end)?;
            index += tag.last_line;
            found.push(JsxTag {
                content: tag.content,
                props_string: tag.props,
            });
        }
        index += 1;
    }
    Ok(found)
}

struct Reader<'a> {
    rest: &'a str,
    depth: usize,
}

const MAX_DEPTH: usize = 100;

impl<'a> Reader<'a> {
    fn skip_space(&mut self) {
        self.rest = self.rest.trim_start_matches(is_space);
        while let Some(comment) = self.rest.strip_prefix("//") {
            let end = comment.find('\n').unwrap_or(comment.len());
            self.rest = comment[end..].trim_start_matches(is_space);
        }
    }

    fn eat(&mut self, char: char) -> bool {
        self.skip_space();
        let rest = self.rest.strip_prefix(char);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn error<T>(&self) -> Result<T> {
        let near: String = self.rest.chars().take(20).collect();
        Err(wrong(format!(
            "A JSX property is not valid near \"{near}\""
        )))
    }

    fn string(&mut self, quote: char) -> Result<String> {
        let mut out = String::new();
        let mut chars = self.rest.chars();
        while let Some(char) = chars.next() {
            if char == quote {
                self.rest = chars.as_str();
                return Ok(out);
            }
            if char != '\\' {
                out.push(char);
                continue;
            }
            out.push(match chars.next() {
                Some('\n') => continue,
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some('b') => '\u{8}',
                Some('f') => '\u{c}',
                Some(kind @ ('u' | 'x')) => {
                    let length = if kind == 'u' { 4 } else { 2 };
                    let digits = chars.as_str().split_at_checked(length);
                    let Some((digits, rest)) = digits else { break };
                    let Ok(code) = u32::from_str_radix(digits, 16) else {
                        break;
                    };
                    chars = rest.chars();
                    char::from_u32(code).unwrap_or('\u{fffd}')
                }
                Some(other) => other,
                None => break,
            });
        }
        self.error()
    }

    fn word(&mut self) -> &'a str {
        let is_end = |char: char| is_space(char) || ",:[]{}\"'`".contains(char);
        let end = self.rest.find(is_end).unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        word
    }

    fn value(&mut self) -> Result<Option<Value>> {
        self.skip_space();
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return self.error();
        }
        let value = match self.rest.chars().next() {
            Some('{') => {
                self.eat('{');
                let mut object = Document::new();
                while !self.eat('}') {
                    let key = match self.rest.chars().next() {
                        Some(quote @ ('"' | '\'' | '`')) => {
                            self.eat(quote);
                            self.string(quote)?
                        }
                        _ => self.word().to_string(),
                    };
                    if key.is_empty() && !self.rest.starts_with(':') || !self.eat(':') {
                        return self.error();
                    }
                    if let Some(value) = self.value()? {
                        object.insert(key, value);
                    }
                    if !self.eat(',') && !self.rest.starts_with('}') {
                        return self.error();
                    }
                }
                Some(object.into())
            }
            Some('[') => {
                self.eat('[');
                let mut items = Vec::new();
                while !self.eat(']') {
                    if self.eat(',') {
                        items.push(Value::Null);
                        continue;
                    }
                    items.push(self.value()?.unwrap_or_default());
                    if !self.eat(',') && !self.rest.starts_with(']') {
                        return self.error();
                    }
                }
                Some(items.into())
            }
            Some(quote @ ('"' | '\'' | '`')) => {
                self.eat(quote);
                Some(self.string(quote)?.into())
            }
            _ => match self.word() {
                "" if self.rest.is_empty() => None,
                "" => return self.error(),
                "undefined" => None,
                "true" => Some(true.into()),
                "false" => Some(false.into()),
                "null" | "NaN" | "Infinity" | "-Infinity" => Some(Value::Null),
                word => Some(number(word).unwrap_or_else(|| word.into())),
            },
        };
        self.depth -= 1;
        Ok(value)
    }
}

fn number(word: &str) -> Option<Value> {
    let digits = word.strip_prefix(['-', '+']).unwrap_or(word);
    let radix = match digits.get(..2) {
        Some("0x" | "0X") => 16,
        Some("0o" | "0O") => 8,
        Some("0b" | "0B") => 2,
        _ => 10,
    };
    let number = if radix == 10 {
        let is_number = digits.starts_with(|char: char| char.is_ascii_digit() || char == '.')
            && digits.contains(|char: char| char.is_ascii_digit());
        digits.parse::<f64>().ok().filter(|_| is_number)?
    } else {
        u32::from_str_radix(&digits[2..], radix).ok()?.into()
    };
    Some(whole(if word.starts_with('-') {
        -number
    } else {
        number
    }))
}

fn parse_value(text: &str) -> Result<Option<Value>> {
    Reader {
        rest: text,
        depth: 0,
    }
    .value()
}

fn enclosed(text: &str, open: char, close: char) -> (&str, &str) {
    let mut depth = 1;
    for (at, char) in text.char_indices() {
        if char == open {
            depth += 1;
        } else if char == close {
            depth -= 1;
            if depth == 0 {
                return (&text[..at], &text[at + 1..]);
            }
        }
    }
    (text, "")
}

fn quoted(text: &str, quote: char) -> (&str, &str) {
    let mut last = quote;
    for (at, char) in text.char_indices() {
        if char == quote && last != '\\' {
            return (&text[..at], &text[at + 1..]);
        }
        last = char;
    }
    (text, "")
}

pub fn extract_props_from_jsx_props_string(props_string: &str) -> Result<Document> {
    let mut props = Document::new();
    let mut key = String::new();
    let mut rest = props_string;
    while let Some(char) = rest.chars().next() {
        rest = &rest[char.len_utf8()..];
        if char != '=' && !is_space(char) {
            key.push(char);
            continue;
        }
        if key.is_empty() {
            continue;
        }
        let key = std::mem::take(&mut key);
        if char != '=' {
            props.insert(key, true.into());
            continue;
        }
        let value = match rest.chars().next() {
            None => None,
            Some(quote @ ('"' | '\'')) => {
                let (value, after) = quoted(&rest[1..], quote);
                rest = after;
                Some(value.into())
            }
            Some('{') => {
                let (value, after) = enclosed(&rest[1..], '{', '}');
                rest = after;
                parse_value(value)?
            }
            Some('[') => {
                let (value, after) = enclosed(&rest[1..], '[', ']');
                rest = after;
                parse_value(&format!("[{value}]"))?
            }
            Some(_) => {
                let (value, after) = rest.split_at(rest.find(is_space).unwrap_or(rest.len()));
                rest = after;
                Some(value.into())
            }
        };
        match value {
            Some(value) => props.insert(key, value),
            None => props.shift_remove(&key),
        };
    }
    if !key.is_empty() {
        props.insert(key, true.into());
    }
    Ok(props)
}

fn escape_quotes(value: &Value) -> Value {
    match value {
        Value::String(text) => text.replace('\'', "\\'").into(),
        Value::Array(items) => items.iter().map(escape_quotes).collect(),
        Value::Object(object) => {
            let entries = object.iter();
            let entries = entries.map(|(key, value)| (key.clone(), escape_quotes(value)));
            Value::Object(entries.collect())
        }
        other => other.clone(),
    }
}

pub fn props_to_jsx_string(props: &Document) -> String {
    let props = props.iter().filter_map(|(key, value)| {
        Some(match value {
            Value::Null | Value::Bool(false) => return None,
            Value::Bool(true) => key.clone(),
            Value::String(text) => format!("{key}=\"{}\"", text.replace('"', "&quot;")),
            Value::Number(_) => format!("{key}={{{}}}", to_text(value)),
            Value::Array(items) => {
                let items = items.iter().map(|item| to_json_text(&escape_quotes(item)));
                format!("{key}={{[{}]}}", items.collect::<Vec<_>>().join(", "))
            }
            Value::Object(_) => format!("{key}={{{}}}", to_json_text(&escape_quotes(value))),
        })
    });
    props.collect::<Vec<_>>().join(" ")
}

pub fn frontmatter_to_object(frontmatter: &str) -> Document {
    let mut object = Document::new();
    let mut is_inside = false;
    for line in frontmatter.trim_matches(is_space).split('\n') {
        if line.trim_matches(is_space) == "---" {
            is_inside = !is_inside;
        } else if is_inside {
            let (key, value) = line.split_once(':').unwrap_or((line, ""));
            let key = key.trim_matches(is_space);
            object.insert(key.into(), value.trim_matches(is_space).into());
        }
    }
    numbers_first(&object)
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect()
}

fn numbers_first(object: &Document) -> impl Iterator<Item = (&String, &Value)> {
    let index = |key: &str| {
        key.parse::<u32>()
            .ok()
            .filter(|index| index.to_string() == key)
    };
    let mut entries: Vec<_> = object.iter().collect();
    entries.sort_by_key(|(key, _)| index(key).map_or((1, 0), |index| (0, index)));
    entries.into_iter()
}

pub fn object_to_frontmatter(object: &Document) -> Option<String> {
    if object.is_empty() {
        return None;
    }
    let lines = numbers_first(object).map(|(key, value)| match value {
        Value::Array(items) => {
            let items = items.iter().map(|item| match item {
                Value::Null => String::new(),
                item => to_text(item),
            });
            format!("{key}: {}\n", items.collect::<Vec<_>>().join(", "))
        }
        value => format!("{key}: {}\n", to_text(value)),
    });
    Some(format!("---\n{}---\n", lines.collect::<String>()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frontmatter {
    pub content: String,
    pub frontmatter: String,
}

pub fn extract_frontmatter(mdx: &str) -> Frontmatter {
    let end = FRONTMATTER.find(mdx).map_or(0, |found| found.end());
    let (frontmatter, content) = mdx.split_at(end);
    Frontmatter {
        content: content.trim_matches(is_space).into(),
        frontmatter: frontmatter.trim_matches(is_space).into(),
    }
}
