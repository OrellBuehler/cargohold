use cargohold_contracts::{Value, js_number_to_string, to_json};

pub fn is_truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(Value::Number(number)) => number.as_f64().is_some_and(|number| number != 0.0),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(_) | Value::Object(_)) => true,
    }
}

pub fn to_text(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(value) => value.to_string(),
        Value::Number(number) => js_number_to_string(number.as_f64().unwrap_or(f64::NAN)),
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(|item| match item {
                Value::Null => String::new(),
                item => to_text(item),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

pub fn to_json_text(value: &Value) -> String {
    to_json(value)
        .ok()
        .and_then(|json| String::from_utf8(json).ok())
        .unwrap_or_default()
}

pub fn text_length(text: &str) -> i64 {
    text.encode_utf16().count() as i64
}

fn number_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    let digits = |start: usize| {
        bytes[start..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
    };
    let sign = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let whole = digits(sign);
    let mut end = sign + whole;
    let mut fraction = 0;
    if bytes.get(end) == Some(&b'.') {
        fraction = digits(end + 1);
        if whole + fraction > 0 {
            end += 1 + fraction;
        }
    }
    if whole + fraction == 0 {
        return 0;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        let exponent = digits(end + 1 + sign);
        if exponent > 0 {
            end += 1 + sign + exponent;
        }
    }
    end
}

fn infinity(text: &str) -> Option<f64> {
    let (sign, text) = match text.strip_prefix('-') {
        Some(text) => (-1.0, text),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    text.starts_with("Infinity").then_some(sign * f64::INFINITY)
}

pub fn parse_float(text: &str) -> f64 {
    let text = text.trim_start();
    infinity(text).unwrap_or_else(|| text[..number_length(text)].parse().unwrap_or(f64::NAN))
}

pub fn to_number(value: &Value) -> f64 {
    let text = match value {
        Value::Null => return 0.0,
        Value::Bool(value) => return f64::from(u8::from(*value)),
        Value::Number(number) => return number.as_f64().unwrap_or(f64::NAN),
        Value::String(text) => text.trim().to_string(),
        Value::Array(_) | Value::Object(_) => to_text(value).trim().to_string(),
    };
    if text.is_empty() {
        return 0.0;
    }
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(digits) = text.to_ascii_lowercase().strip_prefix(prefix)
            && !digits.starts_with('+')
        {
            return u64::from_str_radix(digits, radix).map_or(f64::NAN, |number| number as f64);
        }
    }
    if matches!(text.as_str(), "Infinity" | "+Infinity" | "-Infinity") {
        return parse_float(&text);
    }
    if number_length(&text) == text.len() {
        parse_float(&text)
    } else {
        f64::NAN
    }
}

pub fn is_number(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::String(text) if text.trim().is_empty() => false,
        value => !to_number(value).is_nan(),
    }
}

#[cfg(test)]
mod tests {
    use cargohold_contracts::json;

    use super::*;

    #[test]
    fn values_convert_like_javascript() {
        for (value, number, text) in [
            (json!(" 1.5 "), 1.5, " 1.5 "),
            (json!("-.5e1"), -5.0, "-.5e1"),
            (json!("0x1F"), 31.0, "0x1F"),
            (json!("5."), 5.0, "5."),
            (json!(""), 0.0, ""),
            (json!(true), 1.0, "true"),
            (json!([[7]]), 7.0, "7"),
            (json!("-Infinity"), f64::NEG_INFINITY, "-Infinity"),
        ] {
            assert_eq!(to_number(&value), number, "{value}");
            assert_eq!(to_text(&value), text);
        }
        for value in [
            json!("1a"),
            json!("inf"),
            json!({}),
            json!([1, null]),
            json!("0x+1"),
        ] {
            assert!(to_number(&value).is_nan(), "{value}");
        }
        assert_eq!(to_text(&json!([1, null, { "a": 1 }])), "1,,[object Object]");
        assert_eq!(parse_float("12px"), 12.0);
        assert_eq!(parse_float("1e"), 1.0);
        assert!(parse_float("e1").is_nan() && parse_float("").is_nan());
        assert!(is_number(&json!(false)) && !is_number(&json!(" ")) && !is_number(&json!(null)));
        assert!(!is_truthy(Some(&json!(0.0))) && is_truthy(Some(&json!([]))));
    }
}
