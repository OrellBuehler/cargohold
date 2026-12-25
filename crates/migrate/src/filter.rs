#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TablesFilter(pub Vec<String>);

impl TablesFilter {
    pub fn matches(&self, table: &str) -> bool {
        let mut is_named = self.0.is_empty();
        for pattern in &self.0 {
            match pattern.strip_prefix('!') {
                Some(pattern) if matches(pattern, table) => return false,
                Some(_) => is_named = true,
                None => is_named |= matches(pattern, table),
            }
        }
        is_named
    }
}

fn matches(pattern: &str, text: &str) -> bool {
    let Some(next) = pattern.chars().next() else {
        return text.is_empty();
    };
    let rest = &pattern[next.len_utf8()..];
    if next == '*' {
        let mut ends = text.char_indices().map(|(end, _)| end).chain([text.len()]);
        return ends.any(|start| matches(rest, &text[start..]));
    }
    let mut letters = text.chars();
    letters
        .next()
        .is_some_and(|letter| next == '?' || next == letter)
        && matches(rest, letters.as_str())
}
