const PLAIN: [(&str, &str); 48] = [
    ("àáâãäåāăą", "a"),
    ("ÀÁÂÃÄÅĀĂĄ", "A"),
    ("çćĉċč", "c"),
    ("ÇĆĈĊČ", "C"),
    ("ðďđ", "d"),
    ("ÐĎĐ", "D"),
    ("èéêëēĕėęě", "e"),
    ("ÈÉÊËĒĔĖĘĚ", "E"),
    ("ĝğġģ", "g"),
    ("ĜĞĠĢ", "G"),
    ("ĥħ", "h"),
    ("ĤĦ", "H"),
    ("ìíîïĩīĭįı", "i"),
    ("ÌÍÎÏĨĪĬĮİ", "I"),
    ("ĵ", "j"),
    ("Ĵ", "J"),
    ("ķĸ", "k"),
    ("Ķ", "K"),
    ("ĺļľŀł", "l"),
    ("ĹĻĽĿŁ", "L"),
    ("ñńņňŋ", "n"),
    ("ÑŃŅŇŊ", "N"),
    ("òóôõöøōŏő", "o"),
    ("ÒÓÔÕÖØŌŎŐ", "O"),
    ("ŕŗř", "r"),
    ("ŔŖŘ", "R"),
    ("śŝşšſ", "s"),
    ("ŚŜŞŠ", "S"),
    ("ţťŧ", "t"),
    ("ŢŤŦ", "T"),
    ("ùúûüũūŭůűų", "u"),
    ("ÙÚÛÜŨŪŬŮŰŲ", "U"),
    ("ŵ", "w"),
    ("Ŵ", "W"),
    ("ýÿŷ", "y"),
    ("ÝŶŸ", "Y"),
    ("źżž", "z"),
    ("ŹŻŽ", "Z"),
    ("æ", "ae"),
    ("Æ", "Ae"),
    ("Þ", "Th"),
    ("þ", "th"),
    ("ß", "ss"),
    ("Ĳ", "IJ"),
    ("ĳ", "ij"),
    ("Œ", "Oe"),
    ("œ", "oe"),
    ("ŉ", "'n"),
];

fn without_accents(text: &str) -> String {
    let mut plain = String::new();
    for char in text.chars() {
        match PLAIN.iter().find(|(accented, _)| accented.contains(char)) {
            Some((_, letters)) => plain.push_str(letters),
            None if matches!(u32::from(char), 0x300..=0x36f | 0x20d0..=0x20ff | 0xfe20..=0xfe2f) => {
            }
            None => plain.push(char),
        }
    }
    plain
}

pub(super) fn safe_name(text: impl AsRef<str>) -> String {
    let text = without_accents(text.as_ref());
    let is_letter = |char: char| char.is_ascii_alphabetic() || matches!(char, '_' | '$');
    let trimmed = text.trim_start();
    let mut rest = trimmed.chars();
    let mut name = match rest.next() {
        Some(first) if !is_letter(first) => format!(" {}", rest.as_str()),
        _ => text.clone(),
    };
    name = name
        .chars()
        .map(|char| {
            if is_letter(char) || char.is_ascii_digit() {
                char
            } else {
                ' '
            }
        })
        .collect();
    let mut chars: Vec<char> = name.chars().collect();
    if let ['_', second, ..] = &mut chars[..] {
        second.make_ascii_uppercase();
    }
    let mut camel = Vec::new();
    let mut chars = chars.into_iter().peekable();
    while let Some(char) = chars.next() {
        match chars.peek() {
            Some(next) if char == '_' && next.is_ascii_lowercase() => {
                camel.push(next.to_ascii_uppercase());
                chars.next();
            }
            _ => camel.push(char),
        }
    }
    let mut safe = String::new();
    let mut raises = true;
    for char in camel {
        if char == ' ' {
            raises = true;
        } else {
            safe.push(if raises {
                char.to_ascii_uppercase()
            } else {
                char
            });
            raises = char.is_ascii_digit() || char == '$';
        }
    }
    safe
}
