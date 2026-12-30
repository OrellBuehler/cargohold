use std::{fmt, ops::Range};

use cargohold_contracts::{Value, json};
use regress::{Match, Regex};

use crate::Js;

#[derive(Debug)]
pub struct Pattern {
    regex: Regex,
    source: String,
    flags: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    range: Range<usize>,
    groups: Vec<Option<String>>,
    names: Vec<(String, Option<String>)>,
}

pub trait Search {
    fn search(&self, text: &str, from: usize) -> Option<Found>;

    fn is_global(&self) -> bool {
        false
    }
}

#[macro_export]
macro_rules! pattern {
    ($source:literal) => {
        $crate::pattern!($source, "")
    };
    ($source:literal, $flags:literal) => {{
        static PATTERN: std::sync::LazyLock<$crate::Pattern> =
            std::sync::LazyLock::new(|| $crate::Pattern::known($source, $flags));
        &*PATTERN
    }};
}

impl Pattern {
    pub fn new(source: &str, flags: &str) -> Result<Self, String> {
        let regex = Regex::with_flags(source, flags).map_err(|error| error.to_string())?;
        Ok(Self {
            regex,
            source: source.into(),
            flags: flags.into(),
        })
    }

    pub fn known(source: &str, flags: &str) -> Self {
        match Self::new(source, flags) {
            Ok(pattern) => pattern,
            Err(error) => panic!("the pattern /{source}/{flags} is not valid: {error}"),
        }
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn place_in(&self, text: &str) -> Option<usize> {
        let found = self.search(text, 0)?;
        Some(text[..found.range.start].encode_utf16().count())
    }

    pub fn test(&self, text: impl Js) -> bool {
        self.regex.find(&text.to_text()).is_some()
    }
}

impl fmt::Display for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "/{}/{}", self.source, self.flags)
    }
}

impl Found {
    fn new(text: &str, found: &Match) -> Self {
        let part = |range: Option<Range<usize>>| range.map(|range| text[range].to_string());
        Self {
            range: found.range(),
            groups: found.groups().map(part).collect(),
            names: found
                .named_groups()
                .map(|(name, range)| (name.to_string(), part(range)))
                .collect(),
        }
    }

    pub fn group(&self, number: usize) -> Option<&str> {
        self.groups.get(number)?.as_deref()
    }

    fn named(&self, name: &str) -> Option<&str> {
        let (_, text) = self.names.iter().find(|(own, _)| own == name)?;
        text.as_deref()
    }

    fn expand(&self, template: &str, text: &str) -> String {
        let mut result = String::new();
        let mut rest = template;
        while let Some(at) = rest.find('$') {
            result.push_str(&rest[..at]);
            rest = &rest[at + 1..];
            let group = |length: usize| {
                let digits = rest.get(..length)?;
                let is_number = digits.bytes().all(|digit| digit.is_ascii_digit());
                let number = digits
                    .parse()
                    .ok()
                    .filter(|number| is_number && (1..self.groups.len()).contains(number))?;
                Some((self.group(number).unwrap_or_default(), length))
            };
            let (part, length) = match rest.as_bytes().first() {
                Some(b'$') => ("$", 1),
                Some(b'&') => (&text[self.range.clone()], 1),
                Some(b'`') => (&text[..self.range.start], 1),
                Some(b'\'') => (&text[self.range.end..], 1),
                Some(b'<') if !self.names.is_empty() && rest.contains('>') => {
                    let end = rest.find('>').unwrap_or_default();
                    (self.named(&rest[1..end]).unwrap_or_default(), end + 1)
                }
                _ => group(2).or_else(|| group(1)).unwrap_or(("$", 0)),
            };
            result.push_str(part);
            rest = &rest[length..];
        }
        result + rest
    }
}

impl Search for Pattern {
    fn search(&self, text: &str, from: usize) -> Option<Found> {
        let found = self.regex.find_from(text, from).next()?;
        Some(Found::new(text, &found))
    }

    fn is_global(&self) -> bool {
        self.flags.contains('g')
    }
}

impl Search for str {
    fn search(&self, text: &str, from: usize) -> Option<Found> {
        let start = from + text.get(from..)?.find(self)?;
        Some(Found {
            range: start..start + self.len(),
            groups: vec![Some(self.into())],
            names: Vec::new(),
        })
    }
}

impl Search for String {
    fn search(&self, text: &str, from: usize) -> Option<Found> {
        self.as_str().search(text, from)
    }
}

impl<S: Search + ?Sized> Search for &S {
    fn search(&self, text: &str, from: usize) -> Option<Found> {
        S::search(self, text, from)
    }

    fn is_global(&self) -> bool {
        S::is_global(self)
    }
}

fn after(text: &str, at: usize) -> usize {
    at + text[at..].chars().next().map_or(1, char::len_utf8)
}

pub(crate) fn all(text: &str, search: &impl Search) -> Vec<Found> {
    let mut all = Vec::new();
    let mut from = 0;
    while from <= text.len()
        && let Some(found) = search.search(text, from)
    {
        from = match found.range.is_empty() {
            true => after(text, found.range.end),
            false => found.range.end,
        };
        all.push(found);
    }
    all
}

pub fn found(text: &str, pattern: &Pattern) -> Value {
    let found = match pattern.is_global() {
        true => all(text, pattern)
            .into_iter()
            .filter_map(|mut found| found.groups.swap_remove(0))
            .map(Value::from)
            .collect(),
        false => match pattern.search(text, 0) {
            Some(found) => found.groups,
            None => Vec::new(),
        }
        .into_iter()
        .map(Value::from)
        .collect::<Vec<_>>(),
    };
    match found.is_empty() {
        true => Value::Null,
        false => found.into(),
    }
}

pub fn replace(
    text: &str,
    search: &impl Search,
    is_global: bool,
    mut by: impl FnMut(&Found) -> String,
) -> String {
    let all = match is_global {
        true => all(text, search),
        false => search.search(text, 0).into_iter().collect(),
    };
    let mut result = String::new();
    let mut end = 0;
    for found in all {
        result.push_str(&text[end..found.range.start]);
        result.push_str(&by(&found));
        end = found.range.end;
    }
    result + &text[end..]
}

pub fn replace_by_text(text: &str, search: &impl Search, is_global: bool, by: &str) -> String {
    replace(text, search, is_global, |found| found.expand(by, text))
}

pub fn split(text: &str, separator: &impl Search) -> Value {
    if text.is_empty() {
        return match separator.search(text, 0) {
            Some(_) => json!([]),
            None => json!([""]),
        };
    }
    let mut parts = Vec::new();
    let mut start = 0;
    let mut from = 0;
    while from < text.len()
        && let Some(found) = separator.search(text, from)
        && found.range.start < text.len()
    {
        if found.range.end == start {
            from = after(text, start);
            continue;
        }
        parts.push(text[start..found.range.start].into());
        parts.extend(found.groups.into_iter().skip(1).map(Value::from));
        start = found.range.end;
        from = start;
    }
    parts.push(text[start..].into());
    parts.into()
}
