use base64::{
    Engine,
    engine::{
        DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig,
        general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    },
};

use bytes::Bytes;
use serde_json::Value;

use crate::{Js, to_int32, view::from_end};

const FORGIVING: GeneralPurposeConfig = GeneralPurposeConfig::new()
    .with_decode_padding_mode(DecodePaddingMode::Indifferent)
    .with_decode_allow_trailing_bits(true);

pub fn recode(text: impl Js, from: &str, to: &str) -> String {
    text_of(&bytes_of(text, from), to)
}

pub fn byte_at(bytes: &Bytes, at: impl Js) -> Option<Value> {
    let at = at.to_number();
    let byte = bytes.get(at as usize)?;
    (at >= 0.0 && at.fract() == 0.0).then(|| (*byte).into())
}

pub fn byte_part(bytes: &Bytes, from: impl Js, until: impl Js) -> Bytes {
    let from = from_end(&from, 0, bytes.len());
    let until = from_end(&until, bytes.len(), bytes.len());
    bytes.slice(from..until.max(from))
}

pub fn join_bytes(parts: impl IntoIterator<Item = Bytes>) -> Bytes {
    let parts: Vec<u8> = parts.into_iter().flatten().collect();
    parts.into()
}

pub fn byte_list(bytes: &Bytes) -> Value {
    bytes.iter().copied().collect()
}

pub fn bytes_of(text: impl Js, encoding: &str) -> Bytes {
    if let Some(items) = text.list() {
        return items.iter().map(|item| to_int32(item) as u8).collect();
    }
    let text = text.to_text();
    let bytes = match encoding {
        "base64" | "base64url" => from_base64(&text),
        "ascii" | "binary" | "latin1" => text.encode_utf16().map(|unit| unit as u8).collect(),
        "hex" => from_hex(&text),
        _ => text.into_bytes(),
    };
    bytes.into()
}

pub fn text_of(bytes: &[u8], encoding: &str) -> String {
    match encoding {
        "ascii" => bytes.iter().map(|byte| char::from(byte & 0x7f)).collect(),
        "base64" => STANDARD.encode(bytes),
        "base64url" => URL_SAFE_NO_PAD.encode(bytes),
        "binary" | "latin1" => bytes.iter().copied().map(char::from).collect(),
        "hex" => bytes.iter().map(|byte| format!("{byte:02x}")).collect(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn from_base64(text: &str) -> Vec<u8> {
    let text = text.split('=').next().unwrap_or_default();
    let mut text: String = text
        .chars()
        .filter_map(|letter| match letter {
            '-' => Some('+'),
            '_' => Some('/'),
            '+' | '/' => Some(letter),
            letter => letter.is_ascii_alphanumeric().then_some(letter),
        })
        .collect();
    if text.len() % 4 == 1 {
        text.pop();
    }
    let engine = GeneralPurpose::new(&base64::alphabet::STANDARD, FORGIVING);
    engine.decode(text).unwrap_or_default()
}

fn from_hex(text: &str) -> Vec<u8> {
    let digit = |digit: u8| char::from(digit).to_digit(16);
    let (pairs, _) = text.as_bytes().as_chunks();
    pairs
        .iter()
        .map_while(|[high, low]| u8::try_from(digit(*high)? * 16 + digit(*low)?).ok())
        .collect()
}
