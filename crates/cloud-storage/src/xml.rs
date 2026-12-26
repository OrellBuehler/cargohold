pub fn all<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let close = format!("</{name}>");
    let mut found = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('>') else {
            break;
        };
        let tag = &rest[..end];
        let own_name = tag.split([' ', '/']).next();
        if own_name != Some(name) || tag.starts_with('/') {
            continue;
        }
        rest = &rest[end + 1..];
        if tag.ends_with('/') {
            found.push("");
        } else if let Some(end) = rest.find(&close) {
            found.push(&rest[..end]);
            rest = &rest[end..];
        }
    }
    found
}

pub fn text(xml: &str, name: &str) -> Option<String> {
    all(xml, name).first().map(|text| unescape(text))
}

pub fn unescape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let entity = rest
            .find(';')
            .and_then(|end| Some((character(&rest[1..end])?, end + 1)));
        let (character, end) = entity.unwrap_or(('&', 1));
        result.push(character);
        rest = &rest[end..];
    }
    result.push_str(rest);
    result
}

fn character(entity: &str) -> Option<char> {
    Some(match entity {
        "amp" => '&',
        "apos" => '\'',
        "gt" => '>',
        "lt" => '<',
        "quot" => '"',
        entity => {
            let code = entity.strip_prefix('#')?;
            let code = match code.strip_prefix(['x', 'X']) {
                Some(code) => u32::from_str_radix(code, 16),
                None => code.parse(),
            };
            char::from_u32(code.ok()?)?
        }
    })
}

pub fn escape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => result.push_str("&amp;"),
            '<' => result.push_str("&lt;"),
            '>' => result.push_str("&gt;"),
            '"' => result.push_str("&quot;"),
            character => result.push(character),
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elements_and_entities_are_read() {
        let xml = "<?xml version=\"1.0\"?>\n<List xmlns=\"http://a\"><Name>x</Name>\
                   <Part><Number>1</Number><ETag>&quot;a&#x26;b&#39;&quot;</ETag></Part>\
                   <Part><Number>2</Number><ETag/></Part><Parts>3</Parts></List>";
        let parts = all(xml, "Part");
        assert_eq!(parts.len(), 2);
        assert_eq!(text(parts[0], "ETag").as_deref(), Some("\"a&b'\""));
        assert_eq!(text(parts[1], "ETag").as_deref(), Some(""));
        assert_eq!(text(xml, "Parts").as_deref(), Some("3"));
        assert_eq!(text(xml, "Missing"), None);
        assert_eq!(unescape("a & b &x; &lt;"), "a & b &x; <");
        assert_eq!(escape("\"a&b\"<c>"), "&quot;a&amp;b&quot;&lt;c&gt;");
        assert!(all("<Part>", "Part").is_empty());
    }
}
