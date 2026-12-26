use std::sync::Arc;

use cargohold_contracts::{
    BeforeChangeArgs, Document, DocumentExt, Error, Field, FieldAdmin, FieldHookArgs,
    FieldHookOutput, Find, Function, IntoFunction, Result, Select, Value, Where, field, text,
};

use crate::js::is_truthy;

pub type OrderFields = Vec<(String, Option<String>)>;

const DIGITS: &str = "0123456789abcdefghijklmnopqrstuvwxyz";

fn invalid(what: &str, key: &str) -> Error {
    Error::internal(format!("{what}: {key}"))
}

fn digit(letter: Option<char>) -> Option<usize> {
    DIGITS.find(letter?)
}

fn letter(digit: usize) -> char {
    DIGITS
        .as_bytes()
        .get(digit)
        .map_or('0', |byte| char::from(*byte))
}

fn midpoint(low: &str, high: Option<&str>) -> Result<String> {
    if high.is_some_and(|high| low >= high) {
        return Err(not_ascending(low, high.unwrap_or_default()));
    }
    if low.ends_with('0') || high.is_some_and(|high| high.ends_with('0')) {
        return Err(Error::internal("trailing zero"));
    }
    if let Some(high) = high {
        let padded = low.chars().chain(std::iter::repeat('0'));
        let common = high
            .chars()
            .zip(padded)
            .take_while(|(high, low)| high == low);
        let length = common.count();
        if length > 0 {
            let rest = midpoint(low.get(length..).unwrap_or_default(), high.get(length..))?;
            return Ok(format!("{}{rest}", high.get(..length).unwrap_or_default()));
        }
    }
    let first = low.chars().next();
    let low_digit = digit(first).unwrap_or(0);
    let high_digit = high.map_or(Some(DIGITS.len()), |high| digit(high.chars().next()));
    let high_digit = high_digit.unwrap_or(0);
    if high_digit > low_digit + 1 {
        return Ok(letter((low_digit + high_digit).div_ceil(2)).into());
    }
    if let Some(high) = high.filter(|high| high.len() > 1) {
        return Ok(high.get(..1).unwrap_or_default().into());
    }
    let rest = midpoint(low.get(1..).unwrap_or_default(), None)?;
    Ok(format!("{}{rest}", letter(low_digit)))
}

fn not_ascending(low: &str, high: &str) -> Error {
    Error::internal(format!("{low} >= {high}"))
}

struct Key<'a> {
    whole: &'a str,
    fraction: &'a str,
}

fn split(key: &str) -> Result<Key<'_>> {
    let head = key.chars().next().unwrap_or_default();
    let length = match head {
        '0'..='9' => 11 - (head as usize - '0' as usize),
        'a'..='z' => head as usize - 'a' as usize + 2,
        'A'..='Z' => 'Z' as usize - head as usize + 2,
        _ => return Err(invalid("invalid order key head", &head.to_string())),
    };
    let is_smallest = ["00000000000", "A00000000000000000000000000"].contains(&key);
    match key.split_at_checked(length) {
        Some((whole, fraction)) if key.is_ascii() && !is_smallest && !fraction.ends_with('0') => {
            Ok(Key { whole, fraction })
        }
        _ => Err(invalid("invalid order key", key)),
    }
}

fn step(whole: &str, is_up: bool) -> Option<String> {
    let (head, digits) = whole.split_at_checked(1)?;
    let head = head.chars().next()?;
    let (full, empty) = if is_up { ('z', '0') } else { ('0', 'z') };
    let kept = digits.trim_end_matches(full);
    let wrapped = empty.to_string().repeat(digits.len() - kept.len());
    if let Some(last) = kept.chars().last() {
        let last = letter(match digit(Some(last)) {
            Some(digit) if is_up => digit + 1,
            Some(digit) => digit - 1,
            None => 0,
        });
        let kept = kept.get(..kept.len() - 1)?;
        return Some(format!("{head}{kept}{last}{wrapped}"));
    }
    if is_up {
        let grows = head.is_ascii_lowercase();
        return match head {
            '9' | 'Z' => Some("a0".into()),
            'z' => None,
            _ => Some(resized(next(head, true)?, &wrapped, empty, grows)),
        };
    }
    match head {
        'a' => Some("9z".into()),
        '0' | 'A' => None,
        _ => Some(resized(
            next(head, false)?,
            &wrapped,
            empty,
            !head.is_ascii_lowercase(),
        )),
    }
}

fn next(head: char, is_up: bool) -> Option<char> {
    let head = u8::try_from(head).ok()?;
    Some(char::from(if is_up { head + 1 } else { head - 1 }))
}

fn resized(head: char, digits: &str, filler: char, grows: bool) -> String {
    match grows {
        true => format!("{head}{digits}{filler}"),
        false => format!("{head}{}", digits.get(1..).unwrap_or_default()),
    }
}

fn key_between(low: Option<&str>, high: Option<&str>) -> Result<String> {
    let low = low
        .map(|low| Ok::<_, Error>((low, split(low)?)))
        .transpose()?;
    let high = high
        .map(|high| Ok::<_, Error>((high, split(high)?)))
        .transpose()?;
    match (low, high) {
        (None, None) => Ok("a0".into()),
        (None, Some((high, key))) => {
            if ["00000000000", "A00000000000000000000000000"].contains(&key.whole) {
                return Ok(format!(
                    "{}{}",
                    key.whole,
                    midpoint("", Some(key.fraction))?
                ));
            }
            if key.whole < high {
                return Ok(key.whole.into());
            }
            step(key.whole, false).ok_or_else(|| Error::internal("cannot decrement any more"))
        }
        (Some((_, key)), None) => match step(key.whole, true) {
            Some(next) => Ok(next),
            None => Ok(format!("{}{}", key.whole, midpoint(key.fraction, None)?)),
        },
        (Some((low, _)), Some((high, _))) if low >= high => Err(not_ascending(low, high)),
        (Some((_, low)), Some((_, high))) if low.whole == high.whole => {
            let middle = midpoint(low.fraction, Some(high.fraction))?;
            Ok(format!("{}{middle}", low.whole))
        }
        (Some((_, key)), Some((high, _))) => match step(key.whole, true) {
            Some(next) if next.as_str() < high => Ok(next),
            Some(_) => Ok(format!("{}{}", key.whole, midpoint(key.fraction, None)?)),
            None => Err(Error::internal("cannot increment any more")),
        },
    }
}

pub fn keys_between(low: Option<&str>, high: Option<&str>, count: usize) -> Result<Vec<String>> {
    if count == 0 {
        return Ok(Vec::new());
    }
    let key = key_between(low, high)?;
    let mut keys = Vec::with_capacity(count);
    match (low, high) {
        (_, None) => {
            keys.push(key);
            while keys.len() < count {
                keys.push(key_between(keys.last().map(String::as_str), None)?);
            }
        }
        (None, _) => {
            keys.push(key);
            while keys.len() < count {
                keys.push(key_between(None, keys.last().map(String::as_str))?);
            }
            keys.reverse();
        }
        _ => {
            let middle = count / 2;
            keys = keys_between(low, Some(&key), middle)?;
            let after = keys_between(Some(&key), high, count - middle - 1)?;
            keys.push(key);
            keys.extend(after);
        }
    }
    Ok(keys)
}

pub fn order_field(name: &str) -> Field {
    let own_name = name.to_string();
    let admin = FieldAdmin::new()
        .disabled(true)
        .hidden(true)
        .read_only(true);
    text(name)
        .admin(admin)
        .index()
        .before_duplicate(move |_: FieldHookArgs| {
            FieldHookOutput::default().remove_sibling(own_name.clone())
        })
        .into()
}

pub fn join_scope(path: &str, value: Option<&Value>) -> Option<Where> {
    let is_empty = |value: &Value| value.as_object().is_some_and(|value| value.is_empty());
    let value = value.filter(|value| !is_empty(value))?;
    if let Value::Array(values) = value {
        return join_scope(path, values.first());
    }
    if let (Some(relation), Some(value)) = (value.get("relationTo"), value.get("value")) {
        let relation = field(format!("{path}.relationTo")).equals(relation.clone());
        return Some(relation.and(field(format!("{path}.value")).equals(value.clone())));
    }
    if value.is_object() {
        return None;
    }
    Some(field(path).equals(value.clone()))
}

pub fn set_order(fields: OrderFields) -> Function<BeforeChangeArgs, Option<Document>> {
    let fields = Arc::new(fields);
    (move |args: BeforeChangeArgs| {
        let fields = fields.clone();
        async move { add_order(&fields, args).await }
    })
    .into_function()
}

async fn add_order(fields: &OrderFields, args: BeforeChangeArgs) -> Result<Document> {
    let mut data = args.data;
    let original = args.original_doc.as_deref();
    for (name, path) in fields {
        let stored = original.and_then(|doc| doc.get(name));
        if is_truthy(data.get(name)) || is_truthy(stored) {
            continue;
        }
        let scope = path.as_ref().and_then(|path| {
            let given = data.at(path).filter(|value| !value.is_null());
            join_scope(path, given.or_else(|| original?.at(path)))
        });
        let last = Find::new(args.collection.slug.as_str())
            .depth(0)
            .filter(field(name).exists(true).and(scope.unwrap_or_default()))
            .limit(1)
            .override_access(true)
            .pagination(false)
            .select(Select::include([name.as_str()]))
            .sort(format!("-{name}").as_str());
        let read = &args.req.cms.operations.read;
        let last = read.find(args.req.clone(), last).await?.docs;
        let last = last.first().and_then(|doc| doc.text(name));
        let key = key_between(last.filter(|key| !key.is_empty()), None)?;
        data.insert(name.clone(), key.into());
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn keys_equal_payloads() {
        let keys = |low, high, count| keys_between(low, high, count).unwrap().join(" ");
        assert_eq!(keys(None, None, 3), "a0 a1 a2");
        assert_eq!(keys(Some("a0"), Some("a1"), 5), "a05 a09 a0i a0n a0r");
        assert_eq!(keys(None, Some("a0"), 1), "9z");
        assert_eq!(keys(None, Some("90"), 3), "8zx 8zy 8zz");
        assert_eq!(keys(Some("aA"), None, 1), "a0");
    }

    #[test]
    fn a_relationship_in_all_languages_has_no_scope() {
        let scope = |value| join_scope("list", Some(&value));
        assert_eq!(scope(json!({ "en": 1 })), None);
        assert_eq!(scope(json!([2, 3])), Some(field("list").equals(2)));
    }
}
