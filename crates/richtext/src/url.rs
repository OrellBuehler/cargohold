use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use url::Url;

fn is_word(letter: u8) -> bool {
    letter.is_ascii_alphanumeric() || letter == b'_'
}

fn skip(text: &str, is_part: impl Fn(u8) -> bool) -> &str {
    let length = text.bytes().take_while(|letter| is_part(*letter)).count();
    &text[length..]
}

fn split_scheme(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once(':')?;
    let is_valid = scheme.starts_with(|letter: char| letter.is_ascii_alphabetic())
        && scheme
            .bytes()
            .all(|letter| letter.is_ascii_alphanumeric() || b"+.-".contains(&letter));
    is_valid.then_some((scheme, rest))
}

fn after_host(text: &str) -> Option<&str> {
    let mut rest = text;
    let mut labels = 0;
    loop {
        let next = skip(rest, |letter| letter.is_ascii_alphanumeric());
        if next.len() == rest.len() {
            return None;
        }
        labels += 1;
        rest = next;
        match rest.strip_prefix('.') {
            Some(next) if next.starts_with(|letter: char| letter.is_ascii_alphanumeric()) => {
                rest = next;
            }
            _ => return (labels > 1).then_some(rest),
        }
    }
}

fn is_tail(text: &str) -> bool {
    let mut rest = text;
    if let Some(path) = rest.strip_prefix('/') {
        rest = skip(path, |letter| is_word(letter) || b"+~%/-".contains(&letter));
    }
    if let Some(query) = rest.strip_prefix('?') {
        rest = skip(query, |letter| {
            is_word(letter) || b"-;&=%".contains(&letter)
        });
    }
    if let Some(fragment) = rest.strip_prefix('#') {
        let end = skip(fragment, is_word);
        return end.is_empty() && !fragment.is_empty();
    }
    rest.is_empty()
}

fn is_absolute(url: &str) -> bool {
    let host = url.strip_prefix("www.");
    host.and_then(after_host).is_some_and(is_tail) || is_absolute_with_scheme(url)
}

fn is_absolute_with_scheme(url: &str) -> bool {
    let Some((scheme, rest)) = split_scheme(url) else {
        return false;
    };
    let authority = rest.strip_prefix("//").unwrap_or(rest);
    let after_user = skip(authority, |letter| {
        is_word(letter) || b"-;:&=+$,".contains(&letter)
    });
    let hosts = [
        after_user
            .strip_prefix('@')
            .filter(|_| after_user.len() < authority.len()),
        Some(authority),
    ];
    let has_host = hosts
        .into_iter()
        .flatten()
        .filter_map(after_host)
        .any(is_tail);
    has_host
        || matches!(scheme, "tel" | "mailto") && {
            let end = skip(rest, |letter| is_word(letter) || b"+.-".contains(&letter));
            end.len() < rest.len() && is_tail(end)
        }
}

fn is_relative_or_anchor(url: &str) -> bool {
    let is_name = |letter| is_word(letter) || letter == b'-';
    let is_anchor = |text: &str| !text.is_empty() && skip(text, is_name).is_empty();
    if let Some(anchor) = url.strip_prefix('#') {
        return is_anchor(anchor);
    }
    let Some(path) = url.strip_prefix('/') else {
        return false;
    };
    let mut rest = skip(path, |letter| is_word(letter) || b"-./".contains(&letter));
    if let Some(query) = rest.strip_prefix('?') {
        rest = skip(query, |letter| {
            is_word(letter) || b"-;&=%".contains(&letter)
        });
    }
    rest.is_empty() || rest.strip_prefix('#').is_some_and(is_anchor)
}

pub fn validate_url(url: &str) -> bool {
    if url.is_empty() || url.contains(' ') {
        return false;
    }
    if let Some((_, rest)) = split_scheme(url)
        && rest.starts_with('/')
        && rest.len() > 1
        && !rest.starts_with("//")
    {
        return false;
    }
    if url == "https://" || is_absolute(url) || is_relative_or_anchor(url) {
        return true;
    }
    Url::parse(url).is_ok_and(|url| {
        !matches!(url.scheme(), "ftp" | "http" | "https")
            || url.host_str().is_some_and(|host| host.contains('.'))
    })
}

pub fn validate_url_minimal(url: &str) -> bool {
    !url.is_empty() && !url.contains(' ')
}

pub fn sanitize_url(url: &str) -> String {
    let url = url.trim();
    if is_safe(url) || is_safe_data(url) {
        url.into()
    } else {
        "https://".into()
    }
}

pub(crate) fn safe_href(url: &str) -> String {
    let url = url.trim();
    let url: String = url
        .chars()
        .filter(|letter| !letter.is_ascii_control())
        .collect();
    let is_local = ["#", "/", "./", "../"]
        .iter()
        .any(|start| url.starts_with(start));
    match split_scheme(&url) {
        Some((scheme, rest)) if !is_local && !rest.is_empty() => {
            let allowed = ["http", "https", "mailto", "tel"];
            if allowed.iter().any(|own| scheme.eq_ignore_ascii_case(own)) {
                url
            } else {
                "#".into()
            }
        }
        _ => url,
    }
}

fn is_safe(url: &str) -> bool {
    let Some(end) = url.find(['&', ':', '/', '?', '#']) else {
        return true;
    };
    match url.as_bytes()[end] {
        b'&' => false,
        b':' => ["http", "https", "mailto", "ftp", "tel", "file", "sms"]
            .iter()
            .any(|scheme| url[..end].eq_ignore_ascii_case(scheme)),
        _ => true,
    }
}

fn is_safe_data(url: &str) -> bool {
    const TYPES: [&str; 15] = [
        "image/bmp",
        "image/gif",
        "image/jpeg",
        "image/jpg",
        "image/png",
        "image/tiff",
        "image/webp",
        "video/mpeg",
        "video/mp4",
        "video/ogg",
        "video/webm",
        "audio/mp3",
        "audio/oga",
        "audio/ogg",
        "audio/opus",
    ];
    let Some((kind, data)) = url.split_once(',') else {
        return false;
    };
    let kind = kind.to_ascii_lowercase();
    let is_known = kind
        .strip_prefix("data:")
        .and_then(|kind| kind.strip_suffix(";base64"))
        .is_some_and(|kind| TYPES.contains(&kind));
    let data = data.trim_end_matches('=');
    is_known
        && !data.is_empty()
        && data
            .bytes()
            .all(|letter| letter.is_ascii_alphanumeric() || b"+/".contains(&letter))
}

pub(crate) fn encode_component(text: &str) -> String {
    const ENCODED: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'_')
        .remove(b'.')
        .remove(b'!')
        .remove(b'~')
        .remove(b'*')
        .remove(b'\'')
        .remove(b'(')
        .remove(b')');
    utf8_percent_encode(text, ENCODED).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_are_checked_like_in_payload() {
        for line in include_str!("../tests/payload/urls.jsonl").lines() {
            let (url, is_valid, safe, encoded): (String, bool, String, String) =
                serde_json::from_str(line).unwrap();
            assert_eq!(validate_url(&url), is_valid, "{url}");
            assert_eq!(sanitize_url(&url), safe, "{url}");
            assert_eq!(encode_component(&url), encoded, "{url}");
        }
    }
}
