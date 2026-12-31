use super::places;

const STEP: &str = ".prop(";

pub fn is_inside(code: &str, place: &str) -> bool {
    overlaps(code, place).any(|(own, changed)| own >= changed)
}

pub fn is_around(code: &str, place: &str) -> bool {
    overlaps(code, place).next().is_some()
}

fn overlaps(code: &str, place: &str) -> impl Iterator<Item = (usize, usize)> {
    let root = &place[..place.find(STEP).unwrap_or(place.len())];
    let changed = path(&place[root.len()..]);
    places(code, root).filter_map(move |at| {
        let own = path(&code[at + root.len()..]);
        let mut both = own.iter().zip(&changed);
        both.all(|(own, changed)| can_be_same(own, changed))
            .then_some((own.len(), changed.len()))
    })
}

fn path(mut code: &str) -> Vec<&str> {
    let mut keys = Vec::new();
    while let Some(rest) = code.strip_prefix(STEP) {
        let end = end_of_key(rest);
        keys.push(&rest[..end]);
        code = rest[end..].strip_prefix(')').unwrap_or_default();
    }
    keys
}

fn end_of_key(code: &str) -> usize {
    let (mut depth, mut is_text, mut is_escaped) = (0, false, false);
    for (at, letter) in code.char_indices() {
        match letter {
            _ if is_escaped => is_escaped = false,
            '\\' if is_text => is_escaped = true,
            '"' => is_text = !is_text,
            '(' if !is_text => depth += 1,
            ')' if !is_text && depth == 0 => return at,
            ')' if !is_text => depth -= 1,
            _ => {}
        }
    }
    code.len()
}

fn can_be_same(one: &str, other: &str) -> bool {
    match (literal(one), literal(other)) {
        (Some(one), Some(other)) => one == other,
        _ => true,
    }
}

fn literal(key: &str) -> Option<&str> {
    let text = key
        .strip_prefix('"')
        .and_then(|key| key.strip_suffix('"'))
        .filter(|text| !text.contains(['"', '\\']));
    let is_number = !key.is_empty() && key.chars().all(|letter| letter.is_ascii_digit());
    text.or(is_number.then_some(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_seen_in_what_it_can_reach() {
        let list = r#"data.prop("list")"#;
        let item = r#"data.prop("list").prop("0")"#;
        assert!(is_inside(r#"data.prop("list").prop(0).prop("name")"#, item));
        assert!(is_inside(r#"data.prop("list").prop(at)"#, item));
        assert!(is_inside(
            r#"data.prop("list").prop(0)"#,
            r#"data.prop("list").prop(&at.to_string())"#
        ));
        assert!(is_inside(
            r#"data.prop("list").prop(1)"#,
            r#"data.prop("list").prop("#
        ));
        assert!(!is_inside(r#"data.prop("list").prop(1)"#, item));
        assert!(!is_inside(list, item));
        assert!(!is_inside(r#"other.prop("list").prop(0)"#, item));
        assert!(is_around(r#"data.prop("list").length()"#, item));
        assert!(is_around("keys(&data)", item));
        assert!(!is_around(r#"add(data.prop("size"), 1)"#, item));
    }
}
