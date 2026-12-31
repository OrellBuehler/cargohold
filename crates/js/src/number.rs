use cargohold_contracts::js_number_to_string;

use crate::{Js, View, view::is_space};

pub fn count_of(value: impl Js) -> Option<i64> {
    (!value.is_nullish()).then(|| value.to_number() as i64)
}

pub fn parse_float(text: impl Js) -> f64 {
    let text = text.to_text();
    let text = text.trim_start_matches(is_space);
    let sign = usize::from(text.starts_with(['+', '-']));
    if text[sign..].starts_with("Infinity") {
        return text[..sign + "Infinity".len()].parse().unwrap_or(f64::NAN);
    }
    let digits = |from: usize| {
        let rest = text[from..].trim_start_matches(|digit: char| digit.is_ascii_digit());
        text.len() - rest.len()
    };
    let mut end = digits(sign);
    if text[end..].starts_with('.') {
        end = digits(end + 1);
    }
    if text[end..].starts_with(['e', 'E']) {
        let sign = usize::from(text[end + 1..].starts_with(['+', '-']));
        let exponent = digits(end + 1 + sign);
        if exponent > end + 1 + sign {
            end = exponent;
        }
    }
    text[..end].parse().unwrap_or(f64::NAN)
}

pub fn parse_int(text: impl Js, radix: u32) -> f64 {
    let text = text.to_text();
    let text = text.trim_start_matches(is_space);
    let (sign, text) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    let is_hexadecimal = text.starts_with("0x") || text.starts_with("0X");
    let (radix, text) = match radix {
        0 | 16 if is_hexadecimal => (16, &text[2..]),
        0 => (10, text),
        2..=36 => (radix, text),
        _ => return f64::NAN,
    };
    let end = text
        .find(|digit: char| !digit.is_digit(radix))
        .unwrap_or(text.len());
    match (end, radix) {
        (0, _) => f64::NAN,
        (_, 10) => sign * text[..end].parse().unwrap_or(f64::NAN),
        _ => {
            let digits = text[..end]
                .chars()
                .filter_map(|digit| digit.to_digit(radix));
            sign * digits.fold(0.0, |total, digit| {
                total * f64::from(radix) + f64::from(digit)
            })
        }
    }
}

pub fn random() -> f64 {
    let bits = u64::from_le_bytes(random_bytes());
    (bits >> 11) as f64 / (1_u64 << 53) as f64
}

pub fn random_int(start: f64, end: f64) -> f64 {
    let count = (end - start).max(1.0) as u64;
    let limit = u64::MAX - u64::MAX % count;
    loop {
        let number = u64::from_le_bytes(random_bytes());
        if number < limit {
            return start + (number % count) as f64;
        }
    }
}

pub fn random_uuid() -> String {
    let mut bits = u128::from_be_bytes(random_bytes());
    bits = bits & !(0xf << 76) | (0x4 << 76);
    bits = bits & !(0b11 << 62) | (0b10 << 62);
    let text = format!("{bits:032x}");
    let parts = [
        &text[..8],
        &text[8..12],
        &text[12..16],
        &text[16..20],
        &text[20..],
    ];
    parts.join("-")
}

pub fn nanoid(length: impl Js) -> String {
    const LETTERS: &[u8; 64] = b"useandom-26T198340PX75pxJACKVERYMINDBUSHWOLF_GQZbfghjklqvwyzrict";
    let length = length.to_number().max(0.0) as usize;
    let mut bytes = vec![0; length];
    getrandom::fill(&mut bytes).expect("the system has random numbers");
    let letters = bytes.iter().map(|byte| LETTERS[usize::from(byte & 63)]);
    letters.map(char::from).collect()
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system has random numbers");
    bytes
}

pub fn hypot<const N: usize>(numbers: [f64; N]) -> f64 {
    if numbers.iter().any(|number| number.is_infinite()) {
        return f64::INFINITY;
    }
    let largest = largest(numbers.map(f64::abs)).max(0.0);
    if largest == 0.0 || numbers.iter().any(|number| number.is_nan()) {
        return numbers.iter().map(|number| number.abs()).sum();
    }
    let (mut sum, mut lost) = (0.0, 0.0);
    for number in numbers {
        let part = number.abs() / largest;
        let part = part * part - lost;
        let next = sum + part;
        lost = (next - sum) - part;
        sum = next;
    }
    sum.sqrt() * largest
}

pub fn sign(number: f64) -> f64 {
    match number == 0.0 || number.is_nan() {
        true => number,
        false => number.signum(),
    }
}

pub fn clz32(number: f64) -> f64 {
    f64::from(to_int32(number).leading_zeros())
}

pub fn fround(number: f64) -> f64 {
    f64::from(number as f32)
}

pub fn imul(one: f64, two: f64) -> f64 {
    f64::from(to_int32(one).wrapping_mul(to_int32(two)))
}

pub fn letters_of<const N: usize>(codes: [f64; N]) -> String {
    let units: Vec<u16> = codes.map(|code| to_int32(code) as u16).into();
    String::from_utf16_lossy(&units)
}

fn chosen(numbers: impl IntoIterator<Item = f64>, start: f64, of: fn(f64, f64) -> f64) -> f64 {
    let choose = |one: f64, two: f64| match one.is_nan() || two.is_nan() {
        true => f64::NAN,
        false => of(one, two),
    };
    numbers.into_iter().fold(start, choose)
}

pub fn largest(numbers: impl IntoIterator<Item = f64>) -> f64 {
    chosen(numbers, f64::NEG_INFINITY, f64::max)
}

pub fn smallest(numbers: impl IntoIterator<Item = f64>) -> f64 {
    chosen(numbers, f64::INFINITY, f64::min)
}

pub fn numbers(list: impl Js) -> Vec<f64> {
    list.list()
        .into_iter()
        .flatten()
        .map(Js::to_number)
        .collect()
}

pub fn kept_numbers(list: impl Js) -> Vec<f64> {
    let numbers = list.list().into_iter().flatten().map(Js::kept_number);
    numbers.flatten().collect()
}

pub fn to_int32(number: impl Js) -> i32 {
    let number = number.to_number();
    match number.is_finite() {
        true => number.trunc().rem_euclid(4_294_967_296.0) as u32 as i32,
        false => 0,
    }
}

pub fn to_fixed(number: f64, digits: usize) -> String {
    if !number.is_finite() || number.abs() >= 1e21 {
        return js_number_to_string(number);
    }
    let exact = format!("{:.1074}", number.abs());
    let point = exact.find('.').unwrap_or(exact.len());
    let end = match digits {
        0 => point,
        digits => point + 1 + digits,
    };
    let mut text = exact.as_bytes()[..end].to_vec();
    if exact[end..].trim_start_matches('.').as_bytes().first() >= Some(&b'5') {
        let mut has_carry = true;
        for digit in text.iter_mut().rev().filter(|digit| **digit != b'.') {
            has_carry = *digit == b'9';
            *digit = if has_carry { b'0' } else { *digit + 1 };
            if !has_carry {
                break;
            }
        }
        if has_carry {
            text.insert(0, b'1');
        }
    }
    let sign = if number < 0.0 { "-" } else { "" };
    format!("{sign}{}", String::from_utf8_lossy(&text))
}

pub fn in_radix(value: impl Js, radix: impl Js) -> String {
    let radix = radix.to_number().trunc();
    let number = match value.view() {
        View::Number(number)
            if number.is_finite() && radix != 10.0 && (2.0..=36.0).contains(&radix) =>
        {
            number
        }
        _ => return value.to_text(),
    };
    let digit = |digit: f64| char::from_digit(digit as u32, 36).unwrap_or('0');
    let number_of = |digit: char| f64::from(digit.to_digit(36).unwrap_or(0));
    let positive = number.abs();
    let mut whole = positive.floor();
    let mut fraction = positive - whole;
    let mut delta = f64::max(0.5 * (positive.next_up() - positive), f64::from_bits(1));
    let mut after = Vec::new();
    while fraction >= delta {
        fraction *= radix;
        delta *= radix;
        let last = fraction.trunc();
        after.push(digit(last));
        fraction -= last;
        let is_up = fraction > 0.5 || (fraction == 0.5 && last % 2.0 != 0.0);
        if is_up && fraction + delta > 1.0 {
            loop {
                match after.pop().map(number_of) {
                    None => {
                        whole += 1.0;
                        break;
                    }
                    Some(last) if last + 1.0 < radix => {
                        after.push(digit(last + 1.0));
                        break;
                    }
                    Some(_) => {}
                }
            }
            break;
        }
    }
    let mut before = Vec::new();
    while whole / radix >= 2.0_f64.powi(53) {
        whole /= radix;
        before.push('0');
    }
    loop {
        before.push(digit(whole % radix));
        whole = ((whole - whole % radix) / radix).trunc();
        if whole <= 0.0 {
            break;
        }
    }
    let sign = if number < 0.0 { "-" } else { "" };
    let point = if after.is_empty() { "" } else { "." };
    let before: String = before.iter().rev().collect();
    let after: String = after.iter().collect();
    format!("{sign}{before}{point}{after}")
}
