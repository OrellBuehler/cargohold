use super::{
    pattern::{
        CODE_FENCE_END, CODE_FENCE_START, CODE_LINE, HEADING, ORDERED_LIST, OWN_CHECK_LIST,
        OWN_CODE_START, OWN_TAG_END, OWN_TAG_START, QUOTE, TABLE_DIVIDER, TABLE_ROW,
        UNORDERED_LIST, find, is_match,
    },
    tree::is_space,
};

fn trailing_spaces(line: &str) -> Option<(&str, &str)> {
    let text = line.trim_end_matches(' ');
    let marker = &line[text.len()..];
    let ends_with_word = text.chars().next_back().is_some_and(|char| !is_space(char));
    (marker.len() >= 2 && ends_with_word).then_some((text, marker))
}

fn has_hard_break(line: &str) -> bool {
    line.ends_with('\\') || trailing_spaces(line).is_some()
}

pub(super) fn hard_break(line: &str) -> Option<(&str, &str)> {
    let text = line.trim_end_matches('\\');
    match line.len() - text.len() {
        0 => trailing_spaces(line),
        count if count % 2 == 1 => Some(line.split_at(line.len() - 1)),
        _ => None,
    }
}

fn is_blank(line: &str) -> bool {
    line.chars().all(|char| matches!(char, ' ' | '\t'))
}

fn starts_block(line: &str) -> bool {
    [
        &*HEADING,
        &*QUOTE,
        &*ORDERED_LIST,
        &*UNORDERED_LIST,
        &*OWN_CHECK_LIST,
        &*TABLE_ROW,
        &*TABLE_DIVIDER,
        &*OWN_TAG_START,
        &*OWN_TAG_END,
    ]
    .into_iter()
    .any(|pattern| is_match(pattern, line))
}

fn ends_code(line: &str) -> bool {
    line.ends_with("```") || line.ends_with("\\`\\`\\`")
}

fn ends_block(line: &str) -> bool {
    is_blank(line)
        || has_hard_break(line)
        || ends_code(line)
        || [&*HEADING, &*OWN_TAG_START, &*OWN_TAG_END]
            .into_iter()
            .any(|pattern| is_match(pattern, line))
}

fn merge_lines(input: &str) -> Vec<String> {
    let mut merged: Vec<String> = Vec::new();
    let mut is_in_code = false;
    let mut depth = 0;
    let mut lines = input.split('\n').peekable();
    while let Some(line) = lines.next() {
        if is_match(&CODE_LINE, line) {
            merged.push(line.into());
            continue;
        }
        if ends_code(line) {
            is_in_code = depth == 0 || depth > 1 && is_in_code;
            depth = usize::saturating_sub(depth, 1);
            merged.push(line.into());
            continue;
        }
        if is_match(&OWN_CODE_START, line) {
            is_in_code = true;
            depth += 1;
            merged.push(line.into());
            continue;
        }
        if is_in_code || is_blank(line) || starts_block(line) {
            merged.push(line.into());
            continue;
        }
        match merged.last_mut().filter(|last| !ends_block(last)) {
            Some(last) => {
                let keeps_marker = lines.peek().is_some() && has_hard_break(line);
                let line = line.trim_start_matches(is_space);
                last.push(' ');
                *last += if keeps_marker {
                    line
                } else {
                    line.trim_end_matches(is_space)
                };
            }
            None => merged.push(line.into()),
        }
    }
    merged
}

pub(super) fn normalize(input: &str) -> Vec<String> {
    let mut lines = merge_lines(input);
    let mut fence = 0;
    for line in &mut lines {
        let trimmed = line.trim_end_matches(is_space);
        let is_plain = if is_match(&CODE_LINE, trimmed) {
            false
        } else if fence == 0 {
            match find(&CODE_FENCE_START, trimmed) {
                Some(found) => {
                    fence = found.group(1).trim_matches(is_space).len();
                    false
                }
                None => !trimmed.is_empty(),
            }
        } else if is_match(&CODE_FENCE_END, trimmed)
            && trimmed.trim_start_matches(is_space).len() >= fence
        {
            fence = 0;
            false
        } else {
            true
        };
        if !is_plain {
            line.truncate(trimmed.len());
        }
    }
    lines
}
