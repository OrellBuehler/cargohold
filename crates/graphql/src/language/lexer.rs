use super::{block_string::dedent, syntax_error};
use crate::error::{GraphqlError, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    EndOfFile,
    Bang,
    Dollar,
    Ampersand,
    ParenLeft,
    ParenRight,
    Spread,
    Colon,
    Equals,
    At,
    BracketLeft,
    BracketRight,
    BraceLeft,
    Pipe,
    BraceRight,
    Name,
    Int,
    Float,
    String,
    BlockString,
}

impl TokenKind {
    pub fn describe(self) -> &'static str {
        match self {
            TokenKind::EndOfFile => "<EOF>",
            TokenKind::Bang => "\"!\"",
            TokenKind::Dollar => "\"$\"",
            TokenKind::Ampersand => "\"&\"",
            TokenKind::ParenLeft => "\"(\"",
            TokenKind::ParenRight => "\")\"",
            TokenKind::Spread => "\"...\"",
            TokenKind::Colon => "\":\"",
            TokenKind::Equals => "\"=\"",
            TokenKind::At => "\"@\"",
            TokenKind::BracketLeft => "\"[\"",
            TokenKind::BracketRight => "\"]\"",
            TokenKind::BraceLeft => "\"{\"",
            TokenKind::Pipe => "\"|\"",
            TokenKind::BraceRight => "\"}\"",
            TokenKind::Name => "Name",
            TokenKind::Int => "Int",
            TokenKind::Float => "Float",
            TokenKind::String => "String",
            TokenKind::BlockString => "BlockString",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Token<'a> {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
    pub text: &'a str,
    pub value: Option<String>,
}

impl Token<'_> {
    pub fn describe(&self) -> String {
        let kind = self.kind.describe();
        match self.kind {
            TokenKind::Name | TokenKind::Int | TokenKind::Float => {
                format!("{kind} \"{}\"", self.text)
            }
            TokenKind::String | TokenKind::BlockString => {
                format!("{kind} \"{}\"", self.value.as_deref().unwrap_or_default())
            }
            _ => kind.into(),
        }
    }
}

fn is_name_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_name_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

pub struct Lexer<'a> {
    source: &'a str,
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a str) -> Self {
        Self { source }
    }

    fn byte(&self, position: usize) -> Option<u8> {
        self.source.as_bytes().get(position).copied()
    }

    fn describe(&self, position: usize) -> String {
        match self.source[position..].chars().next() {
            None => "<EOF>".into(),
            Some('"') => "'\"'".into(),
            Some(character @ ' '..='~') => format!("\"{character}\""),
            Some(character) => format!("U+{:04X}", character as u32),
        }
    }

    fn units(&self, start: usize, count: usize) -> &'a str {
        let rest = &self.source[start..];
        let mut seen = 0;
        let end = rest
            .char_indices()
            .find(|(_, character)| {
                let is_done = seen >= count;
                seen += character.len_utf16();
                is_done
            })
            .map_or(rest.len(), |(end, _)| end);
        &rest[..end]
    }

    fn token(&self, kind: TokenKind, start: usize, end: usize) -> Token<'a> {
        Token {
            kind,
            start,
            end,
            text: &self.source[start..end],
            value: None,
        }
    }

    pub fn next(&self, start: usize) -> Result<Token<'a>> {
        let mut position = start;
        while let Some(byte) = self.byte(position) {
            let single = match byte {
                b'\t' | b' ' | b',' | b'\n' | b'\r' => {
                    position += 1;
                    continue;
                }
                b'#' => {
                    while !matches!(self.byte(position), None | Some(b'\n' | b'\r')) {
                        position += 1;
                    }
                    continue;
                }
                b'!' => TokenKind::Bang,
                b'$' => TokenKind::Dollar,
                b'&' => TokenKind::Ampersand,
                b'(' => TokenKind::ParenLeft,
                b')' => TokenKind::ParenRight,
                b':' => TokenKind::Colon,
                b'=' => TokenKind::Equals,
                b'@' => TokenKind::At,
                b'[' => TokenKind::BracketLeft,
                b']' => TokenKind::BracketRight,
                b'{' => TokenKind::BraceLeft,
                b'|' => TokenKind::Pipe,
                b'}' => TokenKind::BraceRight,
                b'.' if self.source[position..].starts_with("...") => {
                    return Ok(self.token(TokenKind::Spread, position, position + 3));
                }
                b'"' if self.source[position..].starts_with("\"\"\"") => {
                    return self.block_string(position);
                }
                b'"' => return self.string(position),
                b'-' | b'0'..=b'9' => return self.number(position),
                byte if is_name_start(byte) => {
                    let mut end = position + 1;
                    while self.byte(end).is_some_and(is_name_continue) {
                        end += 1;
                    }
                    return Ok(self.token(TokenKind::Name, position, end));
                }
                _ if self.source[position..].starts_with('\u{feff}') => {
                    position += '\u{feff}'.len_utf8();
                    continue;
                }
                b'\'' => {
                    return Err(syntax_error(
                        position,
                        "Unexpected single quote character ('), did you mean to use a double quote (\")?",
                    ));
                }
                _ => {
                    let character = self.describe(position);
                    return Err(syntax_error(
                        position,
                        format!("Unexpected character: {character}."),
                    ));
                }
            };
            return Ok(self.token(single, position, position + 1));
        }
        let end = self.source.len();
        Ok(self.token(TokenKind::EndOfFile, end, end))
    }

    fn digits(&self, start: usize) -> Result<usize> {
        let mut end = start;
        while self.byte(end).is_some_and(|byte| byte.is_ascii_digit()) {
            end += 1;
        }
        if end == start {
            return Err(self.expected_digit(start));
        }
        Ok(end)
    }

    fn expected_digit(&self, position: usize) -> GraphqlError {
        syntax_error(
            position,
            format!(
                "Invalid number, expected digit but got: {}.",
                self.describe(position)
            ),
        )
    }

    fn number(&self, start: usize) -> Result<Token<'a>> {
        let mut kind = TokenKind::Int;
        let mut position = start;
        if self.byte(position) == Some(b'-') {
            position += 1;
        }
        if self.byte(position) == Some(b'0') {
            position += 1;
            if self
                .byte(position)
                .is_some_and(|byte| byte.is_ascii_digit())
            {
                return Err(syntax_error(
                    position,
                    format!(
                        "Invalid number, unexpected digit after 0: {}.",
                        self.describe(position)
                    ),
                ));
            }
        } else {
            position = self.digits(position)?;
        }
        if self.byte(position) == Some(b'.') {
            kind = TokenKind::Float;
            position = self.digits(position + 1)?;
        }
        if matches!(self.byte(position), Some(b'e' | b'E')) {
            kind = TokenKind::Float;
            position += 1;
            if matches!(self.byte(position), Some(b'+' | b'-')) {
                position += 1;
            }
            position = self.digits(position)?;
        }
        if self
            .byte(position)
            .is_some_and(|byte| byte == b'.' || is_name_start(byte))
        {
            return Err(self.expected_digit(position));
        }
        Ok(self.token(kind, start, position))
    }

    fn string(&self, start: usize) -> Result<Token<'a>> {
        let mut position = start + 1;
        let mut value = String::new();
        loop {
            let chunk = position;
            while !matches!(
                self.byte(position),
                None | Some(b'"' | b'\\' | b'\n' | b'\r')
            ) {
                position += 1;
            }
            value.push_str(&self.source[chunk..position]);
            match self.byte(position) {
                Some(b'"') => {
                    let mut token = self.token(TokenKind::String, start, position + 1);
                    token.value = Some(value);
                    return Ok(token);
                }
                Some(b'\\') => {
                    let (character, size) = self.escape(position)?;
                    value.push(character);
                    position += size;
                }
                _ => return Err(syntax_error(position, "Unterminated string.")),
            }
        }
    }

    fn escape(&self, position: usize) -> Result<(char, usize)> {
        let simple = match self.byte(position + 1) {
            Some(b'u') if self.byte(position + 2) == Some(b'{') => {
                return self.long_unicode(position);
            }
            Some(b'u') => return self.short_unicode(position),
            Some(b'"') => '"',
            Some(b'\\') => '\\',
            Some(b'/') => '/',
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            _ => {
                return Err(syntax_error(
                    position,
                    format!(
                        "Invalid character escape sequence: \"{}\".",
                        self.units(position, 2)
                    ),
                ));
            }
        };
        Ok((simple, 2))
    }

    fn hex(&self, position: usize) -> Option<u32> {
        char::from(self.byte(position)?).to_digit(16)
    }

    fn long_unicode(&self, position: usize) -> Result<(char, usize)> {
        let mut point = 0_u32;
        let mut size = 3;
        while size < 12 {
            let at = position + size;
            size += 1;
            if self.byte(at) == Some(b'}') {
                match char::from_u32(point) {
                    Some(character) if size >= 5 => return Ok((character, size)),
                    _ => break,
                }
            }
            let Some(digit) = self.hex(at) else { break };
            point = (point << 4) | digit;
            if point > i32::MAX as u32 {
                break;
            }
        }
        Err(self.invalid_unicode(position, size))
    }

    fn code_unit(&self, position: usize) -> Option<u32> {
        (0..4).try_fold(0, |code, index| {
            Some((code << 4) | self.hex(position + index)?)
        })
    }

    fn short_unicode(&self, position: usize) -> Result<(char, usize)> {
        if let Some(code) = self.code_unit(position + 2) {
            if let Some(character) = char::from_u32(code) {
                return Ok((character, 6));
            }
            if (0xd800..0xdc00).contains(&code)
                && self.source.as_bytes()[position + 6..].starts_with(b"\\u")
                && let Some(trailing) = self.code_unit(position + 8)
                && (0xdc00..0xe000).contains(&trailing)
                && let Some(character) =
                    char::from_u32(0x10000 + ((code - 0xd800) << 10) + (trailing - 0xdc00))
            {
                return Ok((character, 12));
            }
        }
        Err(self.invalid_unicode(position, 6))
    }

    fn invalid_unicode(&self, position: usize, size: usize) -> GraphqlError {
        syntax_error(
            position,
            format!(
                "Invalid Unicode escape sequence: \"{}\".",
                self.units(position, size)
            ),
        )
    }

    fn block_string(&self, start: usize) -> Result<Token<'a>> {
        let mut position = start + 3;
        let mut lines = vec![String::new()];
        loop {
            let rest = &self.source[position..];
            if rest.starts_with("\"\"\"") {
                let mut token = self.token(TokenKind::BlockString, start, position + 3);
                token.value = Some(dedent(&lines));
                return Ok(token);
            }
            if rest.starts_with("\\\"\"\"") {
                if let Some(line) = lines.last_mut() {
                    line.push_str("\"\"\"");
                }
                position += 4;
                continue;
            }
            let Some(character) = rest.chars().next() else {
                return Err(syntax_error(position, "Unterminated string."));
            };
            position += character.len_utf8();
            match character {
                '\n' | '\r' => {
                    if character == '\r' && self.byte(position) == Some(b'\n') {
                        position += 1;
                    }
                    lines.push(String::new());
                }
                character => {
                    if let Some(line) = lines.last_mut() {
                        line.push(character);
                    }
                }
            }
        }
    }
}
