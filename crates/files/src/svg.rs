use std::{collections::VecDeque, io};

use crate::content::Content;

const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";
const CHUNK: usize = 64 * 1024;
const BLOCKED: &[&str] = &["embed", "foreignobject", "iframe", "object", "script"];
const ANIMATIONS: &[&str] = &["animate", "animatemotion", "animatetransform", "set"];
const ANIMATED_VALUES: &[&str] = &["by", "from", "to", "values"];
const URLS: &[&str] = &["data", "href", "src"];
const URL_FUNCTIONS: &[&str] = &[
    "clip-path",
    "cursor",
    "fill",
    "filter",
    "marker",
    "marker-end",
    "marker-mid",
    "marker-start",
    "mask",
    "stroke",
];
const READABLE: &[&str] = &[
    "ansi_x3.4-1968",
    "ascii",
    "cp1252",
    "cp819",
    "csisolatin1",
    "csunicode",
    "ibm819",
    "iso-10646-ucs-2",
    "iso-8859-1",
    "iso-ir-100",
    "iso8859-1",
    "iso88591",
    "iso_8859-1",
    "iso_8859-1:1987",
    "l1",
    "latin1",
    "ucs-2",
    "unicode",
    "unicode-1-1-utf-8",
    "unicode11utf8",
    "unicode20utf8",
    "unicodefeff",
    "unicodefffe",
    "us-ascii",
    "utf-16",
    "utf-16be",
    "utf-16le",
    "utf-8",
    "utf8",
    "windows-1252",
    "x-cp1252",
    "x-unicode20utf8",
];
const SINGLE_BYTE: &[&str] = &[
    "cp125",
    "cp866",
    "ibm866",
    "iso-8859-",
    "iso8859-",
    "iso_8859-",
    "koi",
    "latin",
    "macintosh",
    "windows-125",
    "windows-874",
    "x-cp125",
    "x-mac-",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Inspection {
    pub has_unreadable_encoding: bool,
    pub is_safe: bool,
    pub is_svg: bool,
    pub is_valid: bool,
}

pub fn inspect(content: &Content) -> io::Result<Inspection> {
    let encoding = match content.read(0, 4)?[..] {
        [0xff, 0xfe, ..] | [b'<', 0, b'?', 0] => Encoding::Utf16 {
            is_big_endian: false,
        },
        [0xfe, 0xff, ..] | [0, b'<', 0, b'?'] => Encoding::Utf16 {
            is_big_endian: true,
        },
        _ => Encoding::Utf8,
    };
    let (inspection, declared) = Scanner::run(content, encoding)?;
    let Some(declared) = declared else {
        return Ok(inspection);
    };
    let is_single_byte = SINGLE_BYTE.iter().any(|name| declared.starts_with(name));
    let other = if is_single_byte {
        Some(Scanner::run(content, Encoding::SingleByte)?.0)
    } else {
        None
    };
    Ok(Inspection {
        has_unreadable_encoding: true,
        is_safe: false,
        is_svg: inspection.is_svg || other.is_none_or(|other| other.is_svg),
        is_valid: other.unwrap_or(inspection).is_valid,
    })
}

#[derive(Clone, Copy)]
enum Encoding {
    Utf8,
    Utf16 { is_big_endian: bool },
    SingleByte,
}

enum Stop {
    Invalid,
    OtherRoot,
    Failed(io::Error),
}

impl From<io::Error> for Stop {
    fn from(error: io::Error) -> Self {
        Self::Failed(error)
    }
}

type Scan<T = ()> = Result<T, Stop>;

struct Scanner<'a> {
    content: &'a Content,
    encoding: Encoding,
    position: u64,
    undecoded: Vec<u8>,
    chars: VecDeque<char>,
    has_started: bool,
    names: Vec<String>,
    attributes: Vec<(String, String)>,
    unreadable_encoding: Option<String>,
    is_safe: bool,
    is_svg: bool,
    has_root: bool,
    has_closed_root: bool,
    has_doctype: bool,
    style: String,
    style_depth: usize,
}

impl<'a> Scanner<'a> {
    fn run(content: &'a Content, encoding: Encoding) -> io::Result<(Inspection, Option<String>)> {
        let mut scanner = Self {
            content,
            encoding,
            position: 0,
            undecoded: Vec::new(),
            chars: VecDeque::new(),
            has_started: false,
            names: Vec::new(),
            attributes: Vec::new(),
            unreadable_encoding: None,
            is_safe: true,
            is_svg: false,
            has_root: false,
            has_closed_root: false,
            has_doctype: false,
            style: String::new(),
            style_depth: 0,
        };
        let is_valid = match scanner.document() {
            Ok(()) => scanner.has_root,
            Err(Stop::Invalid) => false,
            Err(Stop::OtherRoot) => true,
            Err(Stop::Failed(error)) => return Err(error),
        };
        let inspection = Inspection {
            has_unreadable_encoding: scanner.unreadable_encoding.is_some(),
            is_safe: scanner.has_root && scanner.is_safe && is_valid,
            is_svg: scanner.is_svg,
            is_valid,
        };
        Ok((inspection, scanner.unreadable_encoding))
    }

    fn fill(&mut self) -> Scan<bool> {
        if self.position > 0 && self.has_root && !self.is_svg {
            return Err(Stop::OtherRoot);
        }
        while self.chars.is_empty() && self.position < self.content.size() {
            let bytes = self.content.read(self.position, CHUNK)?;
            if bytes.is_empty() {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
            }
            self.position += bytes.len() as u64;
            self.undecoded.extend_from_slice(&bytes);
            self.decode();
            if !self.has_started && !self.chars.is_empty() {
                self.has_started = true;
                self.chars.pop_front_if(|char| *char == '\u{feff}');
            }
        }
        Ok(!self.chars.is_empty())
    }

    fn decode(&mut self) {
        let is_end = self.position >= self.content.size();
        let bytes = std::mem::take(&mut self.undecoded);
        match self.encoding {
            Encoding::SingleByte => self.chars.extend(bytes.into_iter().map(char::from)),
            Encoding::Utf8 => {
                let mut decoded = 0;
                for chunk in bytes.utf8_chunks() {
                    self.chars.extend(chunk.valid().chars());
                    decoded += chunk.valid().len();
                    let invalid = chunk.invalid();
                    if invalid.is_empty() {
                        continue;
                    }
                    let is_cut_off = std::str::from_utf8(&bytes[decoded..])
                        .is_err_and(|error| error.error_len().is_none());
                    if is_cut_off && !is_end {
                        self.undecoded = bytes[decoded..].to_vec();
                        break;
                    }
                    decoded += invalid.len();
                    self.chars.push_back(char::REPLACEMENT_CHARACTER);
                }
            }
            Encoding::Utf16 { is_big_endian } => {
                let mut units: Vec<u16> = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|unit| {
                        if is_big_endian {
                            u16::from_be_bytes(*unit)
                        } else {
                            u16::from_le_bytes(*unit)
                        }
                    })
                    .collect();
                let mut decoded = units.len() * 2;
                if !is_end && units.last().is_some_and(|unit| unit & 0xfc00 == 0xd800) {
                    units.pop();
                    decoded -= 2;
                }
                let chars = char::decode_utf16(units);
                self.chars
                    .extend(chars.map(|char| char.unwrap_or(char::REPLACEMENT_CHARACTER)));
                if is_end && decoded < bytes.len() {
                    self.chars.push_back(char::REPLACEMENT_CHARACTER);
                } else {
                    self.undecoded = bytes[decoded..].to_vec();
                }
            }
        }
    }

    fn next(&mut self) -> Scan<Option<char>> {
        if self.chars.is_empty() && !self.fill()? {
            return Ok(None);
        }
        Ok(self.chars.pop_front())
    }

    fn char(&mut self) -> Scan<char> {
        self.next()?.ok_or(Stop::Invalid)
    }

    fn after_space(&mut self) -> Scan<char> {
        loop {
            let char = self.char()?;
            if !is_space(char) {
                return Ok(char);
            }
        }
    }

    fn document(&mut self) -> Scan {
        let mut is_first = true;
        while let Some(char) = self.next()? {
            let is_inside = self.has_root && !self.has_closed_root;
            match char {
                '<' => self.markup()?,
                '&' if is_inside => {
                    let entity = self.entity()?;
                    self.text(entity);
                }
                char if is_inside => self.text(char),
                '\u{feff}' if is_first => {}
                char if is_space(char) => {}
                _ => return Err(Stop::Invalid),
            }
            is_first = false;
        }
        if !self.has_closed_root {
            return Err(Stop::Invalid);
        }
        Ok(())
    }

    fn text(&mut self, char: char) {
        if self.style_depth > 0 {
            self.style.push(char);
        }
    }

    fn entity(&mut self) -> Scan<char> {
        let mut name = String::new();
        loop {
            match self.char()? {
                ';' => break,
                char if is_name_start(char) || char == '#' => name.push(char),
                char if is_name(char) && !name.is_empty() => name.push(char),
                _ => return Err(Stop::Invalid),
            }
        }
        let name = name.to_lowercase();
        match name.as_str() {
            "amp" => return Ok('&'),
            "apos" => return Ok('\''),
            "gt" => return Ok('>'),
            "lt" => return Ok('<'),
            "quot" => return Ok('"'),
            _ => {}
        }
        let number = name.strip_prefix('#').ok_or(Stop::Invalid)?;
        let (digits, radix) = match number.strip_prefix('x') {
            Some(digits) => (digits, 16),
            None => (number, 10),
        };
        if digits.starts_with('+') {
            return Err(Stop::Invalid);
        }
        u32::from_str_radix(digits, radix)
            .ok()
            .and_then(char::from_u32)
            .filter(|char| matches!(char, '\t' | '\n' | '\r' | ' '..='\u{fffd}' | '\u{10000}'..))
            .ok_or(Stop::Invalid)
    }

    fn markup(&mut self) -> Scan {
        match self.after_space()? {
            '!' => self.declaration(),
            '?' => self.instruction(),
            '/' => self.end_tag(),
            char if is_name_start(char) => self.start_tag(char),
            _ => Err(Stop::Invalid),
        }
    }

    fn declaration(&mut self) -> Scan {
        let mut name = String::new();
        loop {
            match self.char()? {
                '>' => return Ok(()),
                '"' | '\'' => return Err(Stop::Invalid),
                char => name.push(char),
            }
            if name == "--" {
                return self.comment();
            }
            if name.eq_ignore_ascii_case("[CDATA[") {
                return self.character_data();
            }
            if name.eq_ignore_ascii_case("DOCTYPE") {
                return self.doctype();
            }
        }
    }

    fn comment(&mut self) -> Scan {
        loop {
            if self.char()? == '-' && self.char()? == '-' {
                return match self.char()? {
                    '>' => Ok(()),
                    _ => Err(Stop::Invalid),
                };
            }
        }
    }

    fn character_data(&mut self) -> Scan {
        let mut brackets = 0;
        loop {
            match self.char()? {
                ']' if brackets == 2 => self.text(']'),
                ']' => brackets += 1,
                '>' if brackets == 2 => return Ok(()),
                char => {
                    for _ in 0..brackets {
                        self.text(']');
                    }
                    brackets = 0;
                    self.text(char);
                }
            }
        }
    }

    fn quoted(&mut self, quote: char) -> Scan<String> {
        let mut value = String::new();
        loop {
            match self.char()? {
                char if char == quote => return Ok(value),
                char => value.push(char),
            }
        }
    }

    fn doctype(&mut self) -> Scan {
        if self.has_doctype || self.has_root {
            return Err(Stop::Invalid);
        }
        self.has_doctype = true;
        loop {
            match self.char()? {
                '>' => return Ok(()),
                '[' => {
                    self.is_safe = false;
                    self.internal_subset()?;
                }
                quote @ ('"' | '\'') => {
                    let value = self.quoted(quote)?.to_lowercase();
                    self.is_safe &= !value.contains('[') && !value.contains("<!entity");
                }
                _ => {}
            }
        }
    }

    fn internal_subset(&mut self) -> Scan {
        loop {
            match self.char()? {
                ']' => return Ok(()),
                '<' => match self.char()? {
                    '?' => {
                        self.until_instruction_ends()?;
                    }
                    '!' => self.subset_declaration()?,
                    _ => return Err(Stop::Invalid),
                },
                _ => {}
            }
        }
    }

    fn subset_declaration(&mut self) -> Scan {
        let mut is_start = true;
        loop {
            match self.char()? {
                '>' => return Ok(()),
                '-' if is_start => {
                    return match self.char()? {
                        '-' => self.comment(),
                        _ => Err(Stop::Invalid),
                    };
                }
                quote @ ('"' | '\'') => {
                    self.quoted(quote)?;
                }
                _ => {}
            }
            is_start = false;
        }
    }

    fn until_instruction_ends(&mut self) -> Scan<String> {
        let mut instruction = String::new();
        loop {
            match self.char()? {
                '>' if instruction.ends_with('?') => {
                    instruction.pop();
                    return Ok(instruction);
                }
                char => instruction.push(char),
            }
        }
    }

    fn instruction(&mut self) -> Scan {
        let instruction = self.until_instruction_ends()?;
        let (name, body) = instruction
            .split_once(is_space)
            .unwrap_or((&instruction, ""));
        match name.to_lowercase().as_str() {
            "xml-stylesheet" => self.is_safe = false,
            "xml" => {
                let encoding = declared_encoding(body).map(|name| name.trim().to_lowercase());
                if let Some(encoding) = encoding.filter(|name| !READABLE.contains(&name.as_str())) {
                    self.is_safe = false;
                    self.unreadable_encoding.get_or_insert(encoding);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn end_tag(&mut self) -> Scan {
        let mut name = String::from(self.after_space()?);
        if !name.starts_with(is_name_start) {
            return Err(Stop::Invalid);
        }
        loop {
            match self.char()? {
                '>' => break,
                char if is_name(char) => name.push(char),
                char if is_space(char) => match self.after_space()? {
                    '>' => break,
                    _ => return Err(Stop::Invalid),
                },
                _ => return Err(Stop::Invalid),
            }
        }
        match self.names.last() {
            Some(open) if *open == name => {
                self.close();
                Ok(())
            }
            _ => Err(Stop::Invalid),
        }
    }

    fn start_tag(&mut self, first: char) -> Scan {
        let mut name = String::from(first);
        let mut char = self.char()?;
        while is_name(char) {
            name.push(char);
            char = self.char()?;
        }
        self.attributes.clear();
        loop {
            match char {
                '>' => {
                    self.open(name);
                    return Ok(());
                }
                '/' => {
                    if self.char()? != '>' {
                        return Err(Stop::Invalid);
                    }
                    self.open(name);
                    self.close();
                    return Ok(());
                }
                space if is_space(space) => {}
                _ => return Err(Stop::Invalid),
            }
            char = self.after_space()?;
            if is_name_start(char) {
                self.attribute(char)?;
                char = self.char()?;
            }
        }
    }

    fn attribute(&mut self, first: char) -> Scan {
        let mut name = String::from(first);
        let mut char = self.char()?;
        while is_name(char) {
            name.push(char);
            char = self.char()?;
        }
        if is_space(char) {
            char = self.after_space()?;
        }
        if char != '=' {
            return Err(Stop::Invalid);
        }
        let quote = self.after_space()?;
        if !['"', '\''].contains(&quote) {
            return Err(Stop::Invalid);
        }
        let mut value = String::new();
        loop {
            match self.char()? {
                char if char == quote => break,
                '&' => value.push(self.entity()?),
                char => value.push(char),
            }
        }
        if self.attributes.iter().all(|(other, _)| *other != name) {
            self.attributes.push((name, value));
        }
        Ok(())
    }

    fn open(&mut self, name: String) {
        let local = local_name(&name);
        let local = local.as_str();
        if !self.has_root {
            self.has_root = true;
            let declaration = match name.split_once(':') {
                Some((prefix, _)) if !prefix.is_empty() => format!("xmlns:{prefix}"),
                _ => "xmlns".into(),
            };
            let namespace = self
                .attributes
                .iter()
                .find(|(name, _)| *name == declaration);
            self.is_svg =
                local == "svg" && namespace.is_some_and(|(_, value)| value == SVG_NAMESPACE);
            self.is_safe &= self.is_svg;
        }
        if BLOCKED.contains(&local) {
            self.is_safe = false;
        }
        if local == "style" {
            self.style_depth += 1;
        }
        if ANIMATIONS.contains(&local) && self.has_harmful_animation() {
            self.is_safe = false;
        }
        let is_harmful = |(name, value): &(String, String)| {
            let name = local_name(name);
            let name = name.as_str();
            is_event(name)
                || (name == "style" && has_blocked_style(value))
                || (URLS.contains(&name) && has_blocked_url(value))
                || (URL_FUNCTIONS.contains(&name)
                    && has_url_function(value)
                    && has_blocked_style(value))
        };
        if self.attributes.iter().any(is_harmful) {
            self.is_safe = false;
        }
        self.names.push(name);
    }

    fn has_harmful_animation(&self) -> bool {
        let target = self
            .attributes
            .iter()
            .find(|(name, _)| local_name(name) == "attributename");
        let target = target.map_or(String::new(), |(_, value)| local_name(value.trim()));
        let target = target.as_str();
        let values: Vec<&str> = self
            .attributes
            .iter()
            .filter(|(name, _)| ANIMATED_VALUES.contains(&local_name(name).as_str()))
            .map(|(_, value)| value.as_str())
            .collect();
        let values = values.join(";");
        is_event(target)
            || (URLS.contains(&target) && has_blocked_url(&values))
            || ((target == "style" || URL_FUNCTIONS.contains(&target))
                && has_blocked_style(&values))
    }

    fn close(&mut self) {
        let name = self.names.pop().unwrap_or_default();
        if local_name(&name) == "style" {
            if self.style_depth == 1 {
                self.is_safe &= !has_blocked_style(&self.style);
                self.style.clear();
            }
            self.style_depth -= 1;
        }
        self.has_closed_root |= self.names.is_empty();
    }
}

fn is_space(char: char) -> bool {
    [' ', '\n', '\r', '\t'].contains(&char)
}

fn is_name_start(char: char) -> bool {
    matches!(char,
        ':' | '_' | 'A'..='Z' | 'a'..='z' | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}'
        | '\u{f8}'..='\u{2ff}' | '\u{370}'..='\u{37d}' | '\u{37f}'..='\u{1fff}'
        | '\u{200c}'..='\u{200d}' | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}'
        | '\u{3001}'..='\u{d7ff}' | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}')
}

fn is_name(char: char) -> bool {
    is_name_start(char)
        || matches!(char,
            '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}' | '.' | '-' | '0'..='9')
}

fn local_name(name: &str) -> String {
    let name = name.rsplit_once(':').map_or(name, |(_, name)| name);
    name.to_lowercase()
}

fn is_event(name: &str) -> bool {
    name.strip_prefix("on")
        .is_some_and(|rest| rest.starts_with(|char: char| char.is_ascii_lowercase()))
}

fn declared_encoding(declaration: &str) -> Option<&str> {
    declaration
        .match_indices("encoding")
        .filter(|(index, _)| {
            let before = declaration[..*index].chars().next_back();
            before.is_none_or(char::is_whitespace)
        })
        .find_map(|(index, name)| {
            let rest = declaration[index + name.len()..].trim_start();
            let rest = rest.strip_prefix('=')?.trim_start();
            let quote = rest
                .chars()
                .next()
                .filter(|char| ['"', '\''].contains(char))?;
            let (encoding, _) = rest[1..].split_once(quote)?;
            Some(encoding)
        })
}

fn has_url_function(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    value
        .match_indices("url")
        .any(|(index, name)| value[index + name.len()..].trim_start().starts_with('('))
}

fn has_blocked_url(value: &str) -> bool {
    let value: String = value
        .chars()
        .filter(|char| *char > ' ' && *char != '\x7f')
        .collect();
    let value = value.to_lowercase();
    ["javascript:", "data:text/html", "data:image/svg+xml"]
        .iter()
        .any(|blocked| value.contains(blocked))
}

fn has_blocked_style(value: &str) -> bool {
    let value = decode_style(value);
    value.to_lowercase().contains("@import") || has_blocked_url(&value)
}

fn decode_style(value: &str) -> String {
    let mut plain = String::new();
    let mut rest = value;
    while let Some((before, comment)) = rest.split_once("/*") {
        let Some((_, after)) = comment.split_once("*/") else {
            break;
        };
        plain.push_str(before);
        rest = after;
    }
    plain.push_str(rest);

    let joined = plain
        .replace("\\\r\n", "")
        .replace(['\u{c}', '\r'], "\n")
        .replace("\\\n", "");

    let mut decoded = String::new();
    let mut chars = joined.chars().peekable();
    while let Some(char) = chars.next() {
        if char != '\\' {
            decoded.push(char);
            continue;
        }
        let mut digits = String::new();
        while digits.len() < 6 {
            match chars.next_if(char::is_ascii_hexdigit) {
                Some(digit) => digits.push(digit),
                None => break,
            }
        }
        if digits.is_empty() {
            decoded.extend(chars.next());
            continue;
        }
        chars.next_if(|char| char.is_whitespace());
        let char = u32::from_str_radix(&digits, 16)
            .ok()
            .filter(|code| *code > 0);
        decoded.extend(char.and_then(char::from_u32));
    }
    decoded
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inspect_bytes(data: &[u8]) -> Inspection {
        inspect(&Content::Bytes(data.to_vec().into())).unwrap()
    }

    fn is_safe(inner: &str) -> bool {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{inner}</svg>"#);
        let inspection = inspect_bytes(svg.as_bytes());
        assert!(inspection.is_svg, "{inner}");
        inspection.is_safe
    }

    #[test]
    fn drawings_are_safe() {
        for inner in [
            "",
            "<path d='M0 0'/>",
            "<!-- <script> -->",
            "<style><![CDATA[ .a { fill: red } ]]></style>",
            "<a href='https://example.com'>x &amp; y &#x41;</a>",
            "<rect fill='url(#a)' constructor='x'/>",
            "<animate attributeName='fill' from='red' to='blue'/>",
        ] {
            assert!(is_safe(inner), "{inner}");
        }
    }

    #[test]
    fn active_content_is_not_safe() {
        for inner in [
            "<script/>",
            "<x:ScRiPt/>",
            "<foreignObject/>",
            "<g onload='x'/>",
            "<g ONLOAD='x'/>",
            "<a href='java&#x0A;script:x'/>",
            "<a xlink:href=' data:text/html,x'/>",
            "<g style='background: url(j\\61vascript:x)'/>",
            "<style>@im/**/port 'x'</style>",
            "<style>@\\69mport 'x'</style>",
            "<style><![CDATA[@import]]></style>",
            "<rect fill='url(javascript:x)'/>",
            "<set attributeName='onclick' to='x'/>",
            "<set attributeName='xlink:href' to='javascript:x'/>",
            "<?xml-stylesheet href='x'?>",
            "<?a ??><script/>",
            "<g",
            "&custom;",
        ] {
            assert!(!is_safe(inner), "{inner}");
        }
    }

    #[test]
    fn other_documents_are_not_vector_images() {
        for (data, is_valid) in [
            (&b"<svg/>"[..], true),
            (b"<html xmlns='http://www.w3.org/2000/svg'/>", true),
            (b"<?xml version='1.0'?><a><b/></a>", true),
            (b"<a><b></a>", false),
            (b"text", false),
            (b"", false),
        ] {
            let inspection = inspect_bytes(data);
            assert!(!inspection.is_svg && !inspection.is_safe);
            assert_eq!(inspection.is_valid, is_valid, "{data:?}");
        }
    }

    #[test]
    fn entities_in_the_document_type_are_not_safe() {
        for doctype in [
            "<!DOCTYPE svg [<!ENTITY a 'b]>'>]>",
            "<!DOCTYPE svg [<!-- ' --><?x '?>]>",
            "<!DOCTYPE svg [<?x?>]>",
        ] {
            let svg = format!("{doctype}<svg xmlns='http://www.w3.org/2000/svg'/>");
            let inspection = inspect_bytes(svg.as_bytes());
            assert!(inspection.is_svg && !inspection.is_safe, "{doctype}");
        }
        let svg = b"<!DOCTYPE svg PUBLIC '-//W3C//DTD SVG 1.1//EN' 'x'>\
            <svg xmlns='http://www.w3.org/2000/svg'/>";
        assert!(inspect_bytes(svg).is_safe);
    }

    #[test]
    fn encodings_can_hide_nothing() {
        let svg = "<?xml version='1.0'?><svg xmlns='http://www.w3.org/2000/svg'>ä𝄞</svg>";
        for is_big_endian in [false, true] {
            let bytes: Vec<u8> = svg
                .encode_utf16()
                .flat_map(|unit| {
                    if is_big_endian {
                        unit.to_be_bytes()
                    } else {
                        unit.to_le_bytes()
                    }
                })
                .collect();
            assert!(inspect_bytes(&bytes).is_safe);
        }
        for (encoding, is_svg) in [("utf-7", true), ("shift_jis", true), ("koi8-r", false)] {
            let xml = format!("<?xml version='1.0' encoding='{encoding}'?><a/>");
            let inspection = inspect_bytes(xml.as_bytes());
            assert!(inspection.has_unreadable_encoding && !inspection.is_safe);
            assert_eq!(inspection.is_svg, is_svg, "{encoding}");
        }
        let latin = b"<?xml version='1.0' encoding='ISO-8859-1'?>\
            <svg xmlns='http://www.w3.org/2000/svg'>\xe4</svg>";
        assert!(inspect_bytes(latin).is_safe);
    }

    #[test]
    fn long_files_are_read_in_parts() {
        let text = "ä".repeat(CHUNK);
        assert!(is_safe(&text));
        assert!(!is_safe(&format!("a{text}<script/>")));
    }
}
