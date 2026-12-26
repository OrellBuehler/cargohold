use cargohold_contracts::{Error, Result};
use http::StatusCode;

const LONGEST_NAME: usize = 255;

fn is_control(char: char) -> bool {
    matches!(char, '\0'..='\x1f' | '\u{80}'..='\u{9f}')
}

fn is_windows_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().to_lowercase();
    match stem.as_str() {
        "con" | "prn" | "aux" | "nul" => true,
        _ => ["com", "lpt"].iter().any(|port| {
            stem.strip_prefix(port)
                .is_some_and(|number| number.len() == 1 && number.as_bytes()[0].is_ascii_digit())
        }),
    }
}

pub fn sanitize_stem(name: &str) -> String {
    let mut name: String = name
        .chars()
        .filter(|&char| !is_control(char) && !r#"/?<>\:*|""#.contains(char))
        .collect();
    if name.chars().all(|char| char == '.') || is_windows_reserved(&name) {
        return String::new();
    }
    name.truncate(name.trim_end_matches(['.', ' ']).len());
    name.truncate(name.floor_char_boundary(LONGEST_NAME));
    name
}

pub fn base_name(name: &str) -> Result<String> {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = match name {
        "." | ".." => String::new(),
        name => name.chars().filter(|&char| !is_control(char)).collect(),
    };
    if name.is_empty() {
        return Err(Error::api("Invalid filename", StatusCode::BAD_REQUEST));
    }
    Ok(name)
}

pub fn extension(name: &str) -> &str {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    extension.split(['?', '#']).next().unwrap_or_default()
}

fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(0) => (name, name),
        Some(index) => name.split_at(index),
        None => (name, ""),
    }
}

pub fn safe_name(name: &str, output_extension: Option<&str>) -> Result<String> {
    let base = base_name(name)?;
    let stem = sanitize_stem(split(&base).0);
    let extension = output_extension.unwrap_or_else(|| extension(&base));
    Ok(match extension {
        "" => stem,
        extension => format!("{stem}.{extension}"),
    })
}

pub fn next_name(name: &str) -> String {
    let (stem, extension) = split(name);
    let stem = sanitize_stem(stem);
    let digits = stem.len()
        - stem
            .trim_end_matches(|char: char| char.is_ascii_digit())
            .len();
    let (start, number) = stem.split_at(stem.len() - digits);
    match start.strip_suffix('-').filter(|_| digits > 0) {
        Some(start) => format!("{start}-{}{extension}", increment(number)),
        None => format!("{stem}-1{extension}"),
    }
}

fn increment(number: &str) -> String {
    let mut digits = number.trim_start_matches('0').as_bytes().to_vec();
    for digit in digits.iter_mut().rev() {
        if *digit < b'9' {
            *digit += 1;
            return digits.into_iter().map(char::from).collect();
        }
        *digit = b'0';
    }
    let rest: String = digits.into_iter().map(char::from).collect();
    format!("1{rest}")
}

pub fn is_outside(name: &str) -> bool {
    let name = name.replace('\\', "/");
    let bytes = name.as_bytes();
    let has_drive =
        bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/';
    name.starts_with('/') || has_drive || name.split('/').any(|part| part == "..")
}

pub fn encode(name: &str) -> String {
    let mut encoded = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

pub fn essence(mime_type: &str) -> String {
    let essence = mime_type.split(';').next().unwrap_or_default();
    essence.trim().to_lowercase()
}

pub fn is_svg(name: &str, mime_type: &str) -> Result<bool> {
    let name = safe_name(name, None)?;
    Ok(extension(&name).eq_ignore_ascii_case("svg") || essence(mime_type) == "image/svg+xml")
}

pub fn is_xml(name: &str, mime_type: &str) -> Result<bool> {
    let name = safe_name(name, None)?;
    let extension = extension(&name).to_lowercase();
    Ok(["xml", "xsl", "xslt"].contains(&extension.as_str()) || is_xml_type(mime_type))
}

pub fn is_xml_type(mime_type: &str) -> bool {
    let essence = essence(mime_type);
    ["application/xml", "text/xml", "text/xsl"].contains(&essence.as_str())
        || essence.ends_with("+xml")
}

pub fn can_resize(mime_type: &str) -> bool {
    [
        "image/jpeg",
        "image/png",
        "image/gif",
        "image/webp",
        "image/tiff",
        "image/avif",
    ]
    .contains(&mime_type)
}

pub fn is_image(mime_type: &str) -> bool {
    can_resize(mime_type) || ["image/svg+xml", "image/jxl"].contains(&mime_type)
}

pub fn type_of_extension(name: &str) -> Result<&'static str> {
    let name = safe_name(name, None)?;
    Ok(match extension(&name).to_lowercase().as_str() {
        "css" => "text/css",
        "csv" => "text/csv",
        "htm" | "html" => "text/html",
        "js" => "application/javascript",
        "json" => "application/json",
        "md" => "text/markdown",
        "svg" => "image/svg+xml",
        "xhtml" => "application/xhtml+xml",
        "xml" => "application/xml",
        "yml" => "application/x-yaml",
        _ => "text/plain",
    })
}

pub fn extension_of_type(mime_type: &str) -> &'static str {
    match essence(mime_type).as_str() {
        "text/css" => "css",
        "text/csv" => "csv",
        "text/html" => "html",
        "application/javascript" => "js",
        "application/json" => "json",
        "text/markdown" => "md",
        "image/svg+xml" => "svg",
        "application/xhtml+xml" => "xhtml",
        "application/xml" => "xml",
        "application/x-yaml" => "yml",
        _ => "",
    }
}

pub fn parts(name: &str) -> (String, &str) {
    let extension = name.rsplit('.').next().unwrap_or_default();
    (sanitize_stem(split(name).0), extension)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_made_safe() {
        assert_eq!(safe_name("../a/b:c?.PNG", None).unwrap(), "bc.PNG");
        assert_eq!(safe_name("C:\\photos\\cat.jpg", None).unwrap(), "cat.jpg");
        assert_eq!(safe_name("cat.jpg", Some("webp")).unwrap(), "cat.webp");
        assert_eq!(safe_name("readme", None).unwrap(), "readme");
        assert_eq!(safe_name("a.b.c", None).unwrap(), "a.b.c");
        assert_eq!(safe_name("con.txt", None).unwrap(), ".txt");
        assert!(safe_name("a/..", None).is_err());
        assert_eq!(sanitize_stem("dots. ."), "dots");
        assert_eq!(sanitize_stem(&"ä".repeat(200)).len(), 254);
    }

    #[test]
    fn taken_names_are_counted_up() {
        for (name, next) in [
            ("file.jpg", "file-1.jpg"),
            ("file-1.jpg", "file-2.jpg"),
            ("file-99.jpg", "file-100.jpg"),
            ("file-009.jpg", "file-10.jpg"),
            ("file", "file-1"),
            ("2024.jpg", "2024-1.jpg"),
            ("a-99999999999999999999.jpg", "a-100000000000000000000.jpg"),
        ] {
            assert_eq!(next_name(name), next);
        }
    }

    #[test]
    fn paths_outside_the_folder_are_found() {
        for name in ["/etc/passwd", "..\\a.png", "a/../b.png", "C:\\a.png"] {
            assert!(is_outside(name), "{name}");
        }
        assert!(!is_outside("a..b.png"));
    }
}
