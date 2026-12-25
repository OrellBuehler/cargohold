fn is_blank(character: char) -> bool {
    matches!(character, '\t' | ' ')
}

pub fn dedent(lines: &[String]) -> String {
    let filled = |line: &String| !line.chars().all(is_blank);
    let Some(first) = lines.iter().position(filled) else {
        return String::new();
    };
    let last = lines.iter().rposition(filled).unwrap_or(first);
    let indent = lines
        .iter()
        .skip(1)
        .filter(|line| filled(line))
        .map(|line| line.len() - line.trim_start_matches(is_blank).len())
        .min()
        .unwrap_or_default();
    let lines: Vec<&str> = lines
        .iter()
        .enumerate()
        .map(|(index, line)| match index {
            0 => line.as_str(),
            _ => line.get(indent..).unwrap_or_default(),
        })
        .collect();
    lines[first..=last].join("\n")
}

pub fn is_printable(value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    let mut is_empty_line = true;
    let mut has_indent = false;
    let mut has_common_indent = true;
    let mut seen_line = false;
    for character in value.chars() {
        match character {
            '\n' => {
                if is_empty_line && !seen_line {
                    return false;
                }
                seen_line = true;
                is_empty_line = true;
                has_indent = false;
            }
            '\t' | ' ' => has_indent |= is_empty_line,
            '\0'..='\u{f}' => return false,
            _ => {
                has_common_indent &= has_indent;
                is_empty_line = false;
            }
        }
    }
    !is_empty_line && !(has_common_indent && seen_line)
}

pub fn print(value: &str) -> String {
    let escaped = value.replace("\"\"\"", "\\\"\"\"");
    let normalized = escaped.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let is_single_line = lines.len() == 1;
    let force_leading = !is_single_line
        && lines[1..]
            .iter()
            .all(|line| line.is_empty() || line.starts_with(is_blank));
    let has_trailing_triple = escaped.ends_with("\\\"\"\"");
    let force_trailing = (value.ends_with('"') && !has_trailing_triple) || value.ends_with('\\');
    let is_multiline = !is_single_line
        || value.encode_utf16().count() > 70
        || force_trailing
        || force_leading
        || has_trailing_triple;
    let skip_leading = is_single_line && value.starts_with(is_blank);
    let mut result = String::from("\"\"\"");
    if (is_multiline && !skip_leading) || force_leading {
        result.push('\n');
    }
    result.push_str(&escaped);
    if is_multiline || force_trailing {
        result.push('\n');
    }
    result.push_str("\"\"\"");
    result
}
