pub fn matches_type(mime_type: &str, pattern: &str) -> bool {
    let pattern = pattern.trim().to_lowercase();
    if pattern == "*/*" {
        return true;
    }
    let mime_type = mime_type.trim().to_lowercase();
    let is_split_once = |text: &str| text.matches('/').count() == 1;
    if !is_split_once(&pattern) || !is_split_once(&mime_type) {
        return false;
    }
    let (Some((kind, subtype)), Some((own_kind, own_subtype))) =
        (pattern.split_once('/'), mime_type.split_once('/'))
    else {
        return false;
    };
    !kind.is_empty()
        && !subtype.is_empty()
        && kind != "*"
        && kind == own_kind
        && (subtype == "*" || subtype == own_subtype)
}

pub fn overlap(left: &str, right: &str) -> bool {
    let (left, right) = (left.trim().to_lowercase(), right.trim().to_lowercase());
    if left == "*/*" || right == "*/*" {
        return true;
    }
    let mut left = left.split('/');
    let mut right = right.split('/');
    if left.next() != right.next() {
        return false;
    }
    let (left, right) = (left.next(), right.next());
    left == Some("*") || right == Some("*") || left == right
}

fn is_token(text: &str) -> bool {
    let is_allowed = |char: char| char.is_ascii_alphanumeric() || "_!#$&^.+-".contains(char);
    !text.is_empty() && text.chars().all(is_allowed)
}

pub fn is_pattern(pattern: &str) -> bool {
    match pattern.split_once('/') {
        Some(("*", "*")) => true,
        Some((kind, subtype)) => is_token(kind) && (subtype == "*" || is_token(subtype)),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_types() {
        for (mime_type, pattern, is_match) in [
            ("image/png", "image/png", true),
            ("IMAGE/PNG", " image/* ", true),
            ("image/png", "*/*", true),
            ("image/png", "*/png", false),
            ("image/png", "image/jpeg", false),
            ("image/png", "image/", false),
            ("image", "image/*", false),
            ("image/png/x", "image/*", false),
        ] {
            assert_eq!(matches_type(mime_type, pattern), is_match, "{pattern}");
        }
        assert!(overlap("image/*", "image/png"));
        assert!(overlap("video/mp4", "*/*"));
        assert!(!overlap("image/png", "image/jpeg"));
        assert!(!overlap("image/*", "video/*"));
        assert!(is_pattern("image/svg+xml") && is_pattern("*/*") && is_pattern("image/*"));
        assert!(!is_pattern("*/png") && !is_pattern("image") && !is_pattern("a/b/c"));
    }
}
