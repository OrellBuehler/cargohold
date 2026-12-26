use std::collections::HashMap;

use super::tree::is_space;

pub(super) const BOLD: i64 = 1;
pub(super) const ITALIC: i64 = 2;
pub(super) const STRIKETHROUGH: i64 = 4;
pub(super) const CODE: i64 = 16;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Tag {
    pub mark: &'static str,
    pub format: i64,
}

#[derive(Debug)]
pub(super) struct FoundFormat {
    pub start: usize,
    pub end: usize,
    pub content: String,
    pub format: i64,
}

#[derive(Debug)]
struct Delimiter {
    at: usize,
    char: char,
    length: usize,
    can_open: bool,
    can_close: bool,
    is_active: bool,
}

struct Pair {
    start: usize,
    end: usize,
    content: (usize, usize),
    tag: Tag,
}

pub(super) fn is_escaped(text: &str, at: usize) -> bool {
    let before = text[..at].bytes().rev();
    before.take_while(|byte| *byte == b'\\').count() % 2 == 1
}

fn code_spans(text: &str) -> Vec<(usize, usize, &str)> {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (at, _) in text.match_indices('`') {
        match runs.last_mut() {
            Some((start, length)) if *start + *length == at => *length += 1,
            _ => runs.push((at, 1)),
        }
    }
    let mut next_same: HashMap<usize, Vec<usize>> = HashMap::new();
    for (index, (_, length)) in runs.iter().enumerate().rev() {
        next_same.entry(*length).or_default().push(index);
    }
    let mut spans = Vec::new();
    let mut index = 0;
    while let Some((at, length)) = runs.get(index).copied() {
        let same = next_same.entry(length).or_default();
        while same.last().is_some_and(|other| *other <= index) {
            same.pop();
        }
        let closer = same.last().copied().filter(|_| !is_escaped(text, at));
        let Some(closer) = closer else {
            index += 1;
            continue;
        };
        let (end, _) = runs[closer];
        let mut content = &text[at + length..end];
        if content.len() >= 2
            && content.starts_with(' ')
            && content.ends_with(' ')
            && content.contains(|char| char != ' ')
        {
            content = &content[1..content.len() - 1];
        }
        spans.push((at, end + length, content));
        index = closer + 1;
    }
    spans
}

fn is_punctuation(char: char) -> bool {
    char.is_ascii_punctuation() && char != '\\'
}

fn is_flanking(text: &str, at: usize, length: usize, is_left: bool) -> bool {
    let before = text[..at].chars().next_back();
    let after = text[at + length..].chars().next();
    let (first, second) = if is_left {
        (after, before)
    } else {
        (before, after)
    };
    match first {
        None => false,
        Some(first) if is_space(first) => false,
        Some(first) if !is_punctuation(first) => true,
        _ => second.is_none_or(|second| is_space(second) || is_punctuation(second)),
    }
}

fn can_mark(char: char, text: &str, at: usize, length: usize, is_open: bool) -> bool {
    if !is_flanking(text, at, length, is_open) {
        return false;
    }
    if char != '_' || !is_flanking(text, at, length, !is_open) {
        return true;
    }
    let beside = if is_open {
        text[..at].chars().next_back()
    } else {
        text[at + length..].chars().next()
    };
    beside.is_some_and(is_punctuation)
}

fn delimiters(text: &str, tags: &[Tag], spans: &[(usize, usize, &str)]) -> Vec<Delimiter> {
    let is_mark = |char: char| char != '`' && tags.iter().any(|tag| tag.mark.starts_with(char));
    let mut found = Vec::new();
    let mut spans = spans.iter().peekable();
    let mut chars = text.char_indices().peekable();
    while let Some((at, char)) = chars.next() {
        while spans.next_if(|(_, end, _)| *end <= at).is_some() {}
        let is_in_code = spans.peek().is_some_and(|(start, ..)| *start <= at);
        if !is_mark(char) || is_in_code || is_escaped(text, at) {
            continue;
        }
        let mut length = 1;
        while chars.next_if(|(_, next)| *next == char).is_some() {
            length += 1;
        }
        let can_open = can_mark(char, text, at, length, true);
        let can_close = can_mark(char, text, at, length, false);
        if can_open || can_close {
            found.push(Delimiter {
                at,
                char,
                length,
                can_open,
                can_close,
                is_active: true,
            });
        }
    }
    found
}

fn outermost(mut delimiters: Vec<Delimiter>, tags: &[Tag]) -> Option<Pair> {
    let mut bottoms: HashMap<(char, bool, usize), usize> = HashMap::new();
    let mut result: Option<Pair> = None;
    let mut now = 0;
    while now < delimiters.len() {
        let (openers, rest) = delimiters.split_at_mut(now);
        let closer = &mut rest[0];
        if !closer.is_active || !closer.can_close || closer.length == 0 {
            now += 1;
            continue;
        }
        let key = (closer.char, closer.can_open, closer.length % 3);
        let bottom = bottoms.get(&key).copied().unwrap_or_default();
        let mut found = None;
        for (index, opener) in openers.iter().enumerate().skip(bottom).rev() {
            if !opener.is_active
                || !opener.can_open
                || opener.length == 0
                || opener.char != closer.char
            {
                continue;
            }
            if (opener.can_close || closer.can_open)
                && (opener.length + closer.length) % 3 == 0
                && opener.length % 3 != 0
                && closer.length % 3 != 0
            {
                continue;
            }
            let most = opener.length.min(closer.length);
            let tags = tags
                .iter()
                .filter(|tag| tag.mark.starts_with(opener.char) && tag.mark.len() <= most);
            if let Some(tag) = tags.max_by_key(|tag| tag.mark.len()) {
                found = Some((index, *tag));
                break;
            }
        }
        let Some((index, tag)) = found else {
            bottoms.insert(key, now);
            if !closer.can_open {
                closer.is_active = false;
            }
            now += 1;
            continue;
        };
        for between in &mut openers[index + 1..] {
            between.is_active = false;
        }
        let opener = &mut openers[index];
        let length = tag.mark.len();
        let pair = Pair {
            start: opener.at + opener.length - length,
            end: closer.at + length,
            content: (opener.at + opener.length, closer.at),
            tag,
        };
        if result.as_ref().is_none_or(|result| {
            pair.start < result.start || pair.start == result.start && pair.end > result.end
        }) {
            result = Some(pair);
        }
        opener.length -= length;
        closer.length -= length;
        opener.is_active = opener.length > 0;
        if closer.length > 0 {
            closer.at += length;
        } else {
            closer.is_active = false;
            now += 1;
        }
    }
    result
}

pub(super) fn find_format(text: &str, tags: &[Tag]) -> Option<FoundFormat> {
    let has_code = tags.iter().any(|tag| tag.format == CODE);
    let spans = if has_code {
        code_spans(text)
    } else {
        Vec::new()
    };
    let pair = outermost(delimiters(text, tags, &spans), tags);
    let code = spans.first();
    if let Some((start, end, content)) = code
        && pair
            .as_ref()
            .is_none_or(|pair| pair.start > *start || pair.end < *end)
    {
        return Some(FoundFormat {
            start: *start,
            end: *end,
            content: (*content).into(),
            format: CODE,
        });
    }
    pair.map(|pair| FoundFormat {
        start: pair.start,
        end: pair.end,
        content: text[pair.content.0..pair.content.1].into(),
        format: pair.tag.format,
    })
}

fn reference(text: &str) -> Option<(char, usize)> {
    let rest = text.strip_prefix("&#")?;
    let (digits, radix, most) = match rest.strip_prefix(['x', 'X']) {
        Some(digits) => (digits, 16, 6),
        None => (rest, 10, 7),
    };
    let (digits, _) = digits.split_once(';')?;
    let is_number =
        (1..=most).contains(&digits.len()) && digits.chars().all(|digit| digit.is_digit(radix));
    if !is_number {
        return None;
    }
    let number = u32::from_str_radix(digits, radix).ok()?;
    let char = char::from_u32(number).filter(|char| *char != '\0');
    let length = digits.len() + if radix == 16 { 4 } else { 3 };
    Some((char.unwrap_or('\u{fffd}'), length))
}

pub(super) fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['\\', '&']) {
        out += &rest[..at];
        rest = &rest[at..];
        let after = rest[1..].chars().next();
        if rest.starts_with('\\') {
            if let Some(char) = after.filter(char::is_ascii_punctuation) {
                out.push(char);
                rest = &rest[2..];
                continue;
            }
        } else if let Some((char, length)) = reference(rest) {
            out.push(char);
            rest = &rest[length..];
            continue;
        }
        out += &rest[..1];
        rest = &rest[1..];
    }
    out + rest
}
