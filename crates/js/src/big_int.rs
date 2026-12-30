use cargohold_contracts::{Error, Result, js_number_to_string};

use crate::{Js, View, is_space};

fn range(message: &str) -> Error {
    Error::internal(message).with_name("RangeError")
}

fn known(number: Option<i128>) -> Result<i128> {
    number.ok_or_else(|| range("A BigInt of more than 128 bits is not supported"))
}

pub fn big_int(value: impl Js) -> Result<i128> {
    match value.view() {
        View::Bool(value) => Ok(value.into()),
        View::Number(number) if number.fract() != 0.0 || !number.is_finite() => {
            Err(range(&format!(
                "The number {} cannot be converted to a BigInt because it is not an integer",
                js_number_to_string(number)
            )))
        }
        View::Number(number) => known((number.abs() < 2_f64.powi(127)).then_some(number as i128)),
        View::Undefined | View::Null => {
            let message = format!("Cannot convert {} to a BigInt", value.to_text());
            Err(Error::internal(message).with_name("TypeError"))
        }
        View::Text(_) | View::Array(_) | View::Object(_) => big_int_of(&value.to_text()),
    }
}

fn big_int_of(text: &str) -> Result<i128> {
    let digits = text.trim_matches(is_space);
    let radix = match digits.get(..2) {
        Some("0x" | "0X") => 16,
        Some("0o" | "0O") => 8,
        Some("0b" | "0B") => 2,
        _ => 10,
    };
    let (sign, digits) = match (radix, digits.strip_prefix('-')) {
        (10, Some(rest)) => ("-", rest),
        (10, None) => ("", digits.strip_prefix('+').unwrap_or(digits)),
        _ => ("", &digits[2..]),
    };
    let is_known = digits.chars().all(|digit| digit.is_digit(radix));
    let is_signed = text.contains(['+', '-']);
    match (is_known, digits.is_empty()) {
        (true, true) if !is_signed && radix == 10 => Ok(0),
        (true, false) => known(i128::from_str_radix(&format!("{sign}{digits}"), radix).ok()),
        _ => {
            let message = format!("Cannot convert {text} to a BigInt");
            Err(Error::internal(message).with_name("SyntaxError"))
        }
    }
}

pub fn big_add(one: i128, two: i128) -> Result<i128> {
    known(one.checked_add(two))
}

pub fn big_subtract(one: i128, two: i128) -> Result<i128> {
    known(one.checked_sub(two))
}

pub fn big_multiply(one: i128, two: i128) -> Result<i128> {
    known(one.checked_mul(two))
}

pub fn big_divide(one: i128, two: i128) -> Result<i128> {
    match two {
        0 => Err(range("Division by zero")),
        _ => known(one.checked_div(two)),
    }
}

pub fn big_remainder(one: i128, two: i128) -> Result<i128> {
    match two {
        0 => Err(range("Division by zero")),
        _ => Ok(one.checked_rem(two).unwrap_or(0)),
    }
}

pub fn big_power(base: i128, exponent: i128) -> Result<i128> {
    match (base, u32::try_from(exponent)) {
        (_, Err(_)) if exponent < 0 => Err(range("Exponent must be non-negative")),
        (0 | 1, Err(_)) => Ok(base),
        (-1, Err(_)) => Ok(if exponent % 2 == 0 { 1 } else { -1 }),
        (_, Err(_)) => known(None),
        (_, Ok(exponent)) => known(base.checked_pow(exponent)),
    }
}

pub fn big_shift_left(number: i128, by: i128) -> Result<i128> {
    if by < 0 {
        return big_shift_right(number, big_subtract(0, by)?);
    }
    let moved = u32::try_from(by).ok().and_then(|by| number.checked_shl(by));
    match moved {
        _ if number == 0 => Ok(0),
        Some(moved) => known((moved >> by == number).then_some(moved)),
        None => known(None),
    }
}

pub fn big_shift_right(number: i128, by: i128) -> Result<i128> {
    match by < 0 {
        true => big_shift_left(number, big_subtract(0, by)?),
        false => Ok(number >> by.min(127)),
    }
}

pub fn as_int_n(bits: u32, number: i128) -> i128 {
    match 128_u32.checked_sub(bits) {
        Some(128) => 0,
        Some(rest) => number << rest >> rest,
        None => number,
    }
}

pub fn as_uint_n(bits: u32, number: i128) -> Result<i128> {
    known(match bits {
        0..127 => Some(number & ((1 << bits) - 1)),
        _ => (number >= 0).then_some(number),
    })
}

pub fn big_text(number: i128, radix: u32) -> String {
    let mut digits = Vec::new();
    let mut rest = number.unsigned_abs();
    let radix = radix.clamp(2, 36);
    while rest > 0 || digits.is_empty() {
        digits.extend(char::from_digit((rest % u128::from(radix)) as u32, radix));
        rest /= u128::from(radix);
    }
    if number < 0 {
        digits.push('-');
    }
    digits.into_iter().rev().collect()
}

fn place(bytes: &[u8], at: f64, length: usize) -> Result<usize> {
    let last = bytes.len().checked_sub(length);
    let rule = match last {
        _ if at.is_nan() || at.fract() != 0.0 && at.is_finite() => "an integer".into(),
        None => return Err(range("Attempt to access memory outside buffer bounds")),
        Some(last) if at >= 0.0 && at <= last as f64 => return Ok(at as usize),
        Some(last) => format!(">= 0 and <= {last}"),
    };
    let at = js_number_to_string(at);
    let start = "The value of \"offset\" is out of range.";
    Err(range(&format!("{start} It must be {rule}. Received {at}")))
}

macro_rules! read {
    ($($name:ident $number:ident $from:ident -> $output:ident;)+) => {
        $(pub fn $name(bytes: &[u8], at: f64) -> Result<$output> {
            const LENGTH: usize = size_of::<$number>();
            let start = place(bytes, at, LENGTH)?;
            let found = bytes[start..].first_chunk::<LENGTH>();
            Ok($output::from(found.map_or(0, |found| $number::$from(*found))))
        })+
    };
}

read! {
    read_big_int64_be i64 from_be_bytes -> i128;
    read_big_int64_le i64 from_le_bytes -> i128;
    read_big_uint64_be u64 from_be_bytes -> i128;
    read_big_uint64_le u64 from_le_bytes -> i128;
    read_int16_be i16 from_be_bytes -> f64;
    read_int16_le i16 from_le_bytes -> f64;
    read_int32_be i32 from_be_bytes -> f64;
    read_int32_le i32 from_le_bytes -> f64;
    read_uint16_be u16 from_be_bytes -> f64;
    read_uint16_le u16 from_le_bytes -> f64;
    read_uint32_be u32 from_be_bytes -> f64;
    read_uint32_le u32 from_le_bytes -> f64;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(result: Result<i128>) -> String {
        let error = result.expect_err("fails");
        format!("{}: {}", error.name, error.message)
    }

    #[test]
    fn values_become_integers_as_in_javascript() {
        let same = [
            ("", 0),
            (" 42\n", 42),
            ("-7", -7),
            ("+7", 7),
            ("0xff", 255),
            ("0B101", 5),
            ("0o17", 15),
            ("007", 7),
        ];
        for (text, number) in same {
            assert_eq!(big_int(text).ok(), Some(number), "{text}");
        }
        assert_eq!(big_int(1e21).ok(), Some(1_000_000_000_000_000_000_000));
        assert_eq!(big_int(true).ok(), Some(1));
        for text in ["1.5", "-", "+", "0x", "-0x1", "1n", "a", "1 2"] {
            assert_eq!(
                failure(big_int(text)),
                format!("SyntaxError: Cannot convert {text} to a BigInt")
            );
        }
        assert_eq!(
            failure(big_int(1.5)),
            "RangeError: The number 1.5 cannot be converted to a BigInt because it is not an integer"
        );
        assert_eq!(
            failure(big_int(None::<cargohold_contracts::Value>)),
            "TypeError: Cannot convert undefined to a BigInt"
        );
        assert!(failure(big_int(1e40)).contains("128 bits"));
    }

    #[test]
    fn integers_are_computed_as_in_javascript() {
        assert_eq!(big_divide(-7, 2).ok(), Some(-3));
        assert_eq!(big_remainder(-7, 2).ok(), Some(-1));
        assert_eq!(failure(big_divide(1, 0)), "RangeError: Division by zero");
        assert_eq!(big_power(2, 64).ok(), Some(1 << 64));
        assert_eq!(big_power(-1, 1 << 40).ok(), Some(1));
        assert_eq!(
            failure(big_power(2, -1)),
            "RangeError: Exponent must be non-negative"
        );
        assert!(big_power(2, 127).is_err());
        assert!(big_multiply(1 << 100, 1 << 100).is_err());
        assert_eq!(big_shift_left(1, 64).ok(), Some(1 << 64));
        assert_eq!(big_shift_left(-3, 2).ok(), Some(-12));
        assert_eq!(big_shift_left(12, -2).ok(), Some(3));
        assert_eq!(big_shift_right(-5, 1).ok(), Some(-3));
        assert_eq!(big_shift_right(-5, 500).ok(), Some(-1));
        assert!(big_shift_left(1, 127).is_err());
        assert!(big_shift_left(1, 200).is_err());
        assert_eq!(as_int_n(64, (1 << 64) - 1), -1);
        assert_eq!(as_int_n(8, 200), -56);
        assert_eq!(as_int_n(0, 5), 0);
        assert_eq!(as_uint_n(64, -1).ok(), Some((1 << 64) - 1));
        assert_eq!(as_uint_n(8, 511).ok(), Some(255));
        assert_eq!(big_text(-255, 16), "-ff");
        assert_eq!(big_text(0, 2), "0");
    }

    #[test]
    fn numbers_are_read_from_bytes() {
        let bytes = [0xff, 0, 0, 0, 0, 0, 0, 1, 2];
        assert_eq!(
            read_big_int64_be(&bytes, 0.0).ok(),
            Some(-0xff_ffff_ffff_ffff)
        );
        assert_eq!(
            read_big_uint64_le(&bytes, 0.0).ok(),
            Some(0x0100_0000_0000_00ff)
        );
        assert_eq!(read_uint32_be(&bytes, 5.0).ok(), Some(258.0));
        for (at, rule) in [
            (2.0, ">= 0 and <= 1. Received 2"),
            (-1.0, ">= 0 and <= 1. Received -1"),
            (0.5, "an integer. Received 0.5"),
        ] {
            assert_eq!(
                failure(read_big_int64_be(&bytes, at)),
                format!("RangeError: The value of \"offset\" is out of range. It must be {rule}")
            );
        }
        assert_eq!(
            failure(read_big_int64_be(&bytes[..2], 0.0)),
            "RangeError: Attempt to access memory outside buffer bounds"
        );
    }
}
