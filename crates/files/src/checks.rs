use std::io;

use cargohold_contracts::{Error, FieldError, I18n, Result, Upload};
use http::StatusCode;
use tracing::error;

use crate::{
    content::Content,
    detect::{FileType, detect},
    names::{essence, extension, is_image, is_svg, is_xml, safe_name, type_of_extension},
    svg::inspect,
};

const BOX_LIMIT: usize = 10_000;
const FIRST_BOXES: &[&[u8]] = &[b"free", b"mdat", b"moov", b"wide"];
const ISO_MEDIA: &[&str] = &[
    "audio/mp4",
    "audio/x-m4a",
    "image/avif",
    "image/heic",
    "image/heic-sequence",
    "image/heif",
    "image/heif-sequence",
    "image/x-canon-cr3",
    "video/3gpp",
    "video/3gpp2",
    "video/mp4",
    "video/quicktime",
    "video/x-m4v",
];
const RESTRICTED: &[(&str, &[&str])] = &[
    ("application/x-msdownload", &["exe", "dll", "scr"]),
    ("application/x-executable", &["exe", "com", "app", "action"]),
    ("application/x-msdos-program", &["bat", "cmd"]),
    ("application/x-ms-dos-executable", &["exe", "com"]),
    ("application/x-apple-diskimage", &["dmg"]),
    ("application/x-debian-package", &["deb"]),
    ("application/x-redhat-package-manager", &["rpm"]),
    (
        "application/vnd.microsoft.portable-executable",
        &["exe", "dll"],
    ),
    ("application/x-msi", &["msi"]),
    ("application/java-archive", &["jar", "ear", "war"]),
    ("application/x-desktop", &["desktop"]),
    ("application/x-cpl", &["cpl"]),
    ("application/x-ms-shortcut", &["lnk"]),
    ("application/x-apple-installer", &["pkg"]),
    ("text/html", &["htm", "html", "shtml", "xhtml"]),
    ("application/xhtml+xml", &[]),
    ("application/x-httpd-php", &["php", "phtml"]),
    ("text/javascript", &["js", "jse"]),
    ("application/x-jsp", &["jsp"]),
    ("text/x-python", &["py"]),
    ("text/x-ruby", &["rb"]),
    ("text/x-perl", &["pl"]),
    (
        "application/x-powershell",
        &["ps1", "psc1", "psd1", "psh", "psm1"],
    ),
    ("application/x-vbscript", &["vbe", "vbs"]),
    ("application/x-ms-wsh", &["ws", "wsc", "wsf", "wsh"]),
    ("application/x-asp", &["asp", "aspx"]),
    ("application/x-hta", &["hta"]),
    ("application/x-registry", &["reg"]),
    ("application/x-url", &["url"]),
    ("application/x-workflow", &["workflow"]),
    ("application/x-command", &["command"]),
];
const SVG: FileType = FileType {
    extension: "svg",
    mime_type: "image/svg+xml",
};
const XML: FileType = FileType {
    extension: "xml",
    mime_type: "application/xml",
};

pub fn is_box_type(mime_type: &str) -> bool {
    ISO_MEDIA.contains(&mime_type)
}

fn allows(mime_type: &str, allowed: &[String]) -> bool {
    allowed.is_empty()
        || allowed
            .iter()
            .any(|allowed| mime_type.starts_with(&allowed.replacen('*', "", 1)))
}

fn is_restricted(name: &str, mime_type: &str) -> Result<bool> {
    let name = safe_name(name, None)?;
    let extension = extension(&name).to_lowercase();
    let mime_type = essence(mime_type);
    Ok(RESTRICTED.iter().any(|(restricted, extensions)| {
        *restricted == mime_type || extensions.contains(&extension.as_str())
    }))
}

fn is_pdf(content: &Content) -> io::Result<bool> {
    if !content.read(0, 5)?.starts_with(b"%PDF-") {
        return Ok(false);
    }
    let end = content.read(content.size().saturating_sub(1024), 1024)?;
    let has = |mark: &[u8]| end.windows(mark.len()).any(|window| window == mark);
    Ok(has(b"%%EOF") && has(b"xref"))
}

pub struct Boxes {
    is_valid: bool,
    left: usize,
    position: u64,
    size: u64,
}

impl Boxes {
    pub fn new(size: u64) -> Self {
        Self {
            is_valid: size >= 24,
            left: BOX_LIMIT,
            position: 0,
            size,
        }
    }

    pub fn next_header(&self) -> std::result::Result<(u64, u64), bool> {
        let rest = self.size - self.position;
        match self.is_valid && rest > 0 && self.left > 0 {
            true => Ok((self.position, rest.min(16))),
            false => Err(self.is_valid && rest == 0),
        }
    }

    pub fn read(&mut self, header: &[u8]) {
        self.left -= 1;
        match self.next_box(header) {
            Some(size) => self.position += size,
            None => self.is_valid = false,
        }
    }

    fn next_box(&self, header: &[u8]) -> Option<u64> {
        let rest = self.size - self.position;
        let number = |bytes: &[u8]| {
            bytes
                .iter()
                .fold(0, |number, byte| number << 8 | u64::from(*byte))
        };
        let name = header.get(4..8)?;
        let short = number(&header[..4]);
        let (size, header_size) = match short {
            0 => (rest, 8),
            1 => (number(header.get(8..16)?), 16),
            short => (short, 8),
        };
        if size < header_size || size > rest {
            return None;
        }
        if self.position == 0 {
            let brands = size - header_size;
            let is_type = name == b"ftyp";
            if is_type && (short == 0 || brands < 8 || brands % 4 != 0 || size == self.size)
                || !is_type && !FIRST_BOXES.contains(&name)
            {
                return None;
            }
        }
        Some(size)
    }
}

fn has_valid_boxes(content: &Content) -> io::Result<bool> {
    let mut boxes = Boxes::new(content.size());
    loop {
        match boxes.next_header() {
            Ok((start, length)) => boxes.read(&content.read(start, length as usize)?),
            Err(is_valid) => return Ok(is_valid),
        }
    }
}

pub fn check_name(upload: &Upload, name: &str, mime_type: &str) -> Result<()> {
    let is_allowed = match upload.mime_types.is_empty() {
        true => !is_restricted(name, mime_type)?,
        false => allows(mime_type, &upload.mime_types),
    };
    if is_allowed {
        return Ok(());
    }
    let message = format!("File type '{mime_type}' is not allowed.");
    Err(invalid_file(message))
}

fn is_mime_type(mime_type: &str) -> bool {
    let is_token = |token: &str| {
        let is_allowed =
            |char: char| char.is_ascii_alphanumeric() || "!#$%&'*+.^`|~_-".contains(char);
        !token.is_empty() && token.chars().all(is_allowed)
    };
    let mut parts = mime_type.split(';');
    let essence = parts.next().and_then(|essence| essence.split_once('/'));
    mime_type.trim() == mime_type
        && !mime_type.contains(|char: char| char.is_ascii_control())
        && essence.is_some_and(|(kind, name)| is_token(kind) && is_token(name))
        && parts.all(|parameter| !parameter.trim().is_empty())
}

pub(crate) fn check_client_upload(upload: &Upload, name: &str, mime_type: &str) -> Result<()> {
    let refuse = |message: &str| Err(Error::api(message, StatusCode::BAD_REQUEST));
    if !safe_name(name, None).is_ok_and(|name| !name.trim().is_empty()) {
        return refuse("A valid filename is required for client uploads.");
    }
    let is_free = upload.allow_restricted_file_types;
    if mime_type.is_empty() && is_free {
        return Ok(());
    }
    if !is_mime_type(mime_type) {
        return refuse("A valid MIME type is required for client uploads.");
    }
    if !is_free && (is_svg(name, mime_type)? || is_xml(name, mime_type)?) {
        return refuse("SVG and XML files must be uploaded through Payload.");
    }
    Ok(())
}

pub fn check(
    upload: &Upload,
    content: &Content,
    name: &str,
    mime_type: &str,
) -> Result<Option<FileType>> {
    check_with_boxes(upload, content, name, mime_type, None)
}

pub fn check_with_boxes(
    upload: &Upload,
    content: &Content,
    name: &str,
    mime_type: &str,
    are_boxes_valid: Option<bool>,
) -> Result<Option<FileType>> {
    let mut errors = Vec::new();
    let mut detected = detect(content)?;
    let is_claimed_svg = is_svg(name, mime_type)?;
    let is_xml = is_xml(name, mime_type)?
        || detected.is_some_and(|file_type| file_type.mime_type == XML.mime_type);
    let mut is_harmful = false;
    if is_claimed_svg || is_xml || detected.is_none() && is_image(mime_type) {
        let inspection = inspect(content)?;
        if inspection.is_svg || is_claimed_svg && inspection.has_unreadable_encoding {
            is_harmful = !inspection.is_safe;
            detected = Some(SVG);
        } else if inspection.is_valid && detected.is_none() {
            detected = Some(XML);
        }
    }
    let detected_type = detected.map(|file_type| file_type.mime_type);
    if detected_type.is_some_and(is_box_type)
        && !are_boxes_valid.map_or_else(|| has_valid_boxes(content), Ok)?
    {
        errors.push("Invalid or corrupted ISO base media file.".into());
    }

    if upload.mime_types.is_empty() {
        if !upload.allow_restricted_file_types && is_restricted(name, mime_type)? {
            errors.push(format!(
                "File type '{mime_type}' not allowed {name}: Restricted file type detected -- \
                 set 'allowRestrictedFileTypes' to true to skip this check for this Collection.",
            ));
        }
    } else if let Some(mime_type) = detected_type {
        if !allows(mime_type, &upload.mime_types) {
            errors.push(format!("Invalid MIME type: {mime_type}."));
        } else if mime_type == "application/pdf" && !is_pdf(content)? {
            errors.push("Invalid PDF file.".into());
        }
    } else {
        let mime_type = type_of_extension(name)?;
        if !allows(mime_type, &upload.mime_types) {
            let name = safe_name(name, None)?;
            errors.push(format!(
                "File type {mime_type} (from extension {}) is not allowed.",
                extension(&name)
            ));
        }
    }
    if is_harmful {
        errors.push("SVG file contains potentially harmful content.".into());
    }
    if errors.is_empty() {
        return Ok(detected);
    }
    let message = errors.join(", ");
    error!("{message}");
    Err(invalid_file(message))
}

pub fn invalid_file(message: String) -> Error {
    let error = FieldError {
        label: None,
        locale: None,
        message,
        path: "file".into(),
        table_name: None,
    };
    Error::validation(&I18n::default(), None, None, vec![error])
}

#[cfg(test)]
mod tests {
    use bytes::Bytes;

    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";

    fn message(mime_types: &[&str], content: &'static [u8], name: &str, mime_type: &str) -> String {
        let upload = Upload {
            mime_types: mime_types.iter().copied().map(Into::into).collect(),
            ..Upload::default()
        };
        let content = Bytes::from_static(content).into();
        match check(&upload, &content, name, mime_type) {
            Ok(detected) => detected.map_or("", |file_type| file_type.mime_type).into(),
            Err(error) => error.data.as_ref().unwrap()["errors"][0]["message"]
                .as_str()
                .unwrap()
                .into(),
        }
    }

    #[test]
    fn types_are_checked_by_content() {
        assert_eq!(message(&[], PNG, "a.txt", "text/plain"), "image/png");
        assert_eq!(
            message(&["image/*"], PNG, "a.txt", "text/plain"),
            "image/png"
        );
        assert_eq!(
            message(&["image/jpeg"], PNG, "a.jpg", "image/jpeg"),
            "Invalid MIME type: image/png."
        );
        assert_eq!(
            message(&["image/*"], b"text", "a.png", "image/png"),
            "File type text/plain (from extension png) is not allowed."
        );
        assert_eq!(message(&["text/csv"], b"a,b", "a.csv", "image/png"), "");
        assert_eq!(
            message(
                &["application/pdf"],
                b"%PDF-1.4 broken",
                "a.pdf",
                "application/pdf"
            ),
            "Invalid PDF file."
        );
    }

    #[test]
    fn files_uploaded_from_the_browser_need_a_valid_name_and_type() {
        let refusal = |name: &str, mime_type: &str, allow_restricted_file_types: bool| {
            let upload = Upload {
                allow_restricted_file_types,
                ..Upload::default()
            };
            let result = check_client_upload(&upload, name, mime_type);
            result.err().map(|error| error.message.clone())
        };
        let name = "A valid filename is required for client uploads.";
        let mime_type = "A valid MIME type is required for client uploads.";
        let svg = "SVG and XML files must be uploaded through Payload.";
        assert_eq!(refusal("a.mp4", "video/mp4; codecs=avc1", false), None);
        assert_eq!(refusal("..", "video/mp4", false).unwrap(), name);
        assert_eq!(refusal(" ", "video/mp4", false).unwrap(), name);
        for wrong in [
            "",
            " video/mp4",
            "video",
            "video/",
            "a/b;",
            "a/b\n",
            "a b/c",
        ] {
            assert_eq!(refusal("a.mp4", wrong, false).unwrap(), mime_type);
        }
        assert_eq!(refusal("a.mp4", "", true), None);
        assert_eq!(refusal("a.svg", "video/mp4", false).unwrap(), svg);
        assert_eq!(refusal("a.txt", "text/xml", false).unwrap(), svg);
        assert_eq!(refusal("a.svg", "image/svg+xml", true), None);
    }

    #[test]
    fn dangerous_files_are_refused() {
        let restricted = |name: &str, mime_type: &str| {
            message(&[], b"text", name, mime_type).contains("Restricted file type detected")
        };
        assert!(restricted("a.EXE", "text/plain"));
        assert!(restricted("a.txt", "Text/HTML; charset=utf-8"));
        assert!(!restricted("a.txt", "text/plain"));
        assert_eq!(
            message(
                &[],
                b"<svg xmlns='http://www.w3.org/2000/svg'><script/></svg>",
                "a.svg",
                "image/svg+xml"
            ),
            "SVG file contains potentially harmful content."
        );
    }

    #[test]
    fn boxes_have_to_fill_the_file() {
        let ftyp = b"\0\0\0\x14ftypisom\0\0\0\0isom";
        let with = |rest: &[u8]| {
            let content = Bytes::from([ftyp, rest].concat()).into();
            has_valid_boxes(&content).unwrap()
        };
        assert!(with(b"\0\0\0\x08moov"));
        assert!(with(b"\0\0\0\0mdatanything"));
        assert!(!with(b"\0\0\0\x09moov"));
        assert!(!with(b""));
    }
}
