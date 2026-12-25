use std::net::Ipv6Addr;

use base64::{
    Engine, alphabet,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use cargohold_contracts::{Document, Value};
use url::Url;

use super::{SchemaIssue, prepare::Schemas};

const UUID: &str = "^([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[1-8][0-9a-fA-F]{3}-[89abAB][0-9a-fA-F]{3}-[0-9a-fA-F]{12}|00000000-0000-0000-0000-000000000000|ffffffff-ffff-ffff-ffff-ffffffffffff)$";
const DAY: &str = r"^(?:(?:\d\d[2468][048]|\d\d[13579][26]|\d\d0[48]|[02468][048]00|[13579][26]00)-02-29|\d{4}-(?:(?:0[13578]|1[02])-(?:0[1-9]|[12]\d|3[01])|(?:0[469]|11)-(?:0[1-9]|[12]\d|30)|(?:02)-(?:0[1-9]|1\d|2[0-8])))$";
const MOMENT: &str = r"^(?:(?:\d\d[2468][048]|\d\d[13579][26]|\d\d0[48]|[02468][048]00|[13579][26]00)-02-29|\d{4}-(?:(?:0[13578]|1[02])-(?:0[1-9]|[12]\d|3[01])|(?:0[469]|11)-(?:0[1-9]|[12]\d|30)|(?:02)-(?:0[1-9]|1\d|2[0-8])))T(?:(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d(?:\.\d+)?(?:Z|([+-](?:[01]\d|2[0-3]):[0-5]\d)))$";
const TIME: &str =
    r"^(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d(?:\.\d+)?(?:Z|[+-](?:[01]\d|2[0-3]):[0-5]\d)$";
const FORMATS: [(&str, &str, &str); 23] = [
    (
        "base64",
        "base64-encoded string",
        "^(?:[0-9a-zA-Z+/]{4})*(?:[0-9a-zA-Z+/]{2}==|[0-9a-zA-Z+/]{3}=)?$",
    ),
    (
        "base64url",
        "base64url-encoded string",
        "^(?:[A-Za-z0-9_-]{4})*(?:[A-Za-z0-9_-]{2,3})?$",
    ),
    (
        "cidr",
        "IPv4 range",
        r"^((25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9][0-9]|[0-9])\.){3}(25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9][0-9]|[0-9])\/([0-9]|[1-2][0-9]|3[0-2])$",
    ),
    (
        "credit_card",
        "credit card number",
        r"^\d(?:[ -]?\d){11,18}$",
    ),
    ("cuid", "cuid", "^[cC][0-9a-z]{6,}$"),
    ("cuid2", "cuid2", "^[0-9a-z]+$"),
    ("date", "ISO date", DAY),
    ("date-time", "ISO datetime", MOMENT),
    (
        "duration",
        "ISO duration",
        r"^P(?:(\d+W)|(?!.*W)(?=\d|T\d)(\d+Y)?(\d+M)?(\d+D)?(T(?=\d)(\d+H)?(\d+M)?(\d+([.,]\d+)?S)?)?)$",
    ),
    ("e164", "E.164 number", r"^\+[1-9]\d{6,14}$"),
    (
        "email",
        "email address",
        r"^(?:[A-Za-z0-9_'+\-]+\.)*[A-Za-z0-9_'+\-]*[A-Za-z0-9_+-]@(?:[A-Za-z0-9][A-Za-z0-9\-]*\.)+[A-Za-z]{2,}$",
    ),
    (
        "emoji",
        "emoji",
        r"^(?=[\s\S]*[\p{Extended_Pictographic}\p{Regional_Indicator}\u20E3])[\p{Extended_Pictographic}\p{Emoji_Component}]+$",
    ),
    ("guid", "UUID", UUID),
    (
        "hostname",
        "hostname",
        r"^(?=.{1,253}\.?$)[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[-0-9a-zA-Z]{0,61}[0-9a-zA-Z])?)*\.?$",
    ),
    (
        "iban",
        "IBAN",
        r"^[A-Z]{2}(?!00|01|99)\d{2}[A-Z0-9]{11,30}$",
    ),
    (
        "ipv4",
        "IPv4 address",
        r"^(?:(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9][0-9]|[0-9])\.){3}(?:25[0-5]|2[0-4][0-9]|1[0-9][0-9]|[1-9][0-9]|[0-9])$",
    ),
    ("ksuid", "KSUID", "^[A-Za-z0-9]{27}$"),
    (
        "mac",
        "MAC address",
        "^(?:[0-9A-F]{2}:){5}[0-9A-F]{2}$|^(?:[0-9a-f]{2}:){5}[0-9a-f]{2}$",
    ),
    ("nanoid", "nanoid", "^[a-zA-Z0-9_-]{21}$"),
    ("ulid", "ULID", "^[0-7][0-9A-HJKMNP-TV-Za-hjkmnp-tv-z]{25}$"),
    ("uuid", "UUID", UUID),
    ("xid", "XID", "^[0-9a-vA-V]{20}$"),
    ("time", "", TIME),
];

pub(super) fn pattern_of(format: &str) -> Option<(&'static str, &'static str)> {
    let known = FORMATS.iter().find(|(name, _, _)| *name == format);
    known.map(|(_, label, pattern)| (*label, *pattern))
}

fn is_ipv6(text: &str) -> bool {
    !text.contains('%') && text.parse::<Ipv6Addr>().is_ok()
}

fn has_luhn_digit(number: &str) -> bool {
    let digits = number.chars().rev().filter_map(|char| char.to_digit(10));
    let sum: u32 = digits
        .enumerate()
        .map(|(index, digit)| match index % 2 {
            0 => digit,
            _ => digit * 2 / 10 + digit * 2 % 10,
        })
        .sum();
    sum.is_multiple_of(10)
}

fn has_iban_digits(iban: &str) -> bool {
    let chars = iban.chars().skip(4).chain(iban.chars().take(4));
    let rest = chars.filter_map(|char| char.to_digit(36));
    let rest = rest.fold(0, |rest, digit| {
        (rest * if digit > 9 { 100 } else { 10 } + digit) % 97
    });
    rest == 1
}

fn is_jwt(text: &str) -> bool {
    const FORGIVING: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let parts: Vec<_> = text.split('.').collect();
    let [header, _, _] = parts.as_slice() else {
        return false;
    };
    let header = FORGIVING.decode(header).ok();
    let header = header.and_then(|header| serde_json::from_slice::<Document>(&header).ok());
    header.is_some_and(|header| {
        header.get("typ").is_none_or(|kind| kind == "JWT")
            && header.get("alg").is_some_and(|algorithm| match algorithm {
                Value::Null | Value::Bool(false) => false,
                Value::Number(number) => number.as_f64() != Some(0.0),
                Value::String(name) => !name.is_empty(),
                _ => true,
            })
    })
}

fn is_ipv6_range(text: &str) -> bool {
    text.split_once('/').is_some_and(|(address, prefix)| {
        let size = prefix.parse::<u8>().ok();
        is_ipv6(address) && size.is_some_and(|size| size <= 128 && size.to_string() == prefix)
    })
}

pub(super) fn flags_of(pattern: &str) -> &'static str {
    if pattern.contains(r"\p{") { "u" } else { "" }
}

pub(super) fn check_text(
    schemas: &Schemas,
    schema: &Document,
    text: &str,
) -> (String, Vec<SchemaIssue>) {
    let format = schema.get("format").and_then(Value::as_str);
    let mut output = text.to_owned();
    let wrong = match format.unwrap_or_default() {
        "uri" | "uri-reference" => {
            let trimmed = text.trim();
            let is_valid = Url::parse(trimmed).is_ok();
            if is_valid {
                output = trimmed.replace(['\t', '\n', '\r'], "");
            }
            (!is_valid).then_some("URL")
        }
        "ipv6" => (!is_ipv6(text)).then_some("IPv6 address"),
        "cidr-v6" => (!is_ipv6_range(text)).then_some("IPv6 range"),
        "time" => {
            return (
                output,
                schemas
                    .check_pattern(Some(TIME), text)
                    .into_iter()
                    .collect(),
            );
        }
        "jwt" => (!is_jwt(text)).then_some("JWT"),
        format => pattern_of(format)
            .filter(|(_, pattern)| {
                let has_checksum = match format {
                    "credit_card" => has_luhn_digit(text),
                    "iban" => has_iban_digits(text),
                    _ => true,
                };
                !has_checksum || !schemas.matches(pattern, text)
            })
            .map(|(label, _)| label),
    };
    let issue = wrong.map(|label| SchemaIssue::rule(format!("Invalid {label}")));
    (output, issue.into_iter().collect())
}
