use std::{borrow::Cow, cmp::Ordering, sync::Arc};

use cargohold_contracts::{
    Api, Document, DocumentRef, FieldOperation, HookOperation, Id, IdType, Locale, Operation,
    PathSegment, Result, User, Value, js_number, js_number_to_string, json,
};
use serde::Serialize;
use unicode_normalization::UnicodeNormalization;

use crate::{
    Collator, cases,
    pattern::{self, Found, Pattern, Search},
    set::{kept_items, key},
    sort::{sort, try_sort},
};

#[derive(Clone, Debug)]
pub enum View<'a> {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    Text(Cow<'a, str>),
    Array(&'a Vec<Value>),
    Object(&'a Document),
}

pub trait Js {
    fn view(&self) -> View<'_>;

    fn is_truthy(&self) -> bool {
        match self.view() {
            View::Undefined | View::Null => false,
            View::Bool(value) => value,
            View::Number(number) => number != 0.0 && !number.is_nan(),
            View::Text(text) => !text.is_empty(),
            View::Array(_) | View::Object(_) => true,
        }
    }

    fn is(&self, other: impl Js) -> bool {
        match (self.view(), other.view()) {
            (View::Undefined, View::Undefined) | (View::Null, View::Null) => true,
            (View::Bool(one), View::Bool(two)) => one == two,
            (View::Number(one), View::Number(two)) => one == two,
            (View::Text(one), View::Text(two)) => one == two,
            (View::Array(one), View::Array(two)) => std::ptr::eq(one, two),
            (View::Object(one), View::Object(two)) => std::ptr::eq(one, two),
            _ => false,
        }
    }

    fn is_undefined(&self) -> bool {
        matches!(self.view(), View::Undefined)
    }

    fn is_null(&self) -> bool {
        matches!(self.view(), View::Null)
    }

    fn is_nullish(&self) -> bool {
        matches!(self.view(), View::Undefined | View::Null)
    }

    fn if_present<T>(&self, work: impl FnOnce(&Self) -> T) -> Option<T>
    where
        Self: Sized,
    {
        (!self.is_nullish()).then(|| work(self))
    }

    fn is_number(&self) -> bool {
        matches!(self.view(), View::Number(number) if number.is_finite())
    }

    fn is_nan(&self) -> bool {
        matches!(self.view(), View::Number(number) if number.is_nan())
    }

    fn kept_number(&self) -> Option<f64> {
        match self.view() {
            View::Undefined => None,
            View::Null => Some(f64::NAN),
            _ => Some(self.to_number()),
        }
    }

    fn missing_as(&self, number: f64) -> View<'_> {
        match self.view() {
            View::Undefined => View::Number(number),
            own => own,
        }
    }

    fn is_safe_integer(&self) -> bool {
        const LARGEST: f64 = 9_007_199_254_740_991.0;
        self.is_whole() && self.to_number().abs() <= LARGEST
    }

    fn is_whole(&self) -> bool {
        matches!(self.view(), View::Number(number) if number.is_finite() && number.fract() == 0.0)
    }

    fn is_array(&self) -> bool {
        matches!(self.view(), View::Array(_))
    }

    fn try_all(&self, mut test: impl FnMut(&Value, i64) -> Result<bool>) -> Result<bool> {
        Ok(self.try_find_index(|item, at| Ok(!test(item, at)?))? < 0)
    }

    fn try_any(&self, test: impl FnMut(&Value, i64) -> Result<bool>) -> Result<bool> {
        Ok(self.try_find_index(test)? >= 0)
    }

    fn try_filter(
        &self,
        mut test: impl FnMut(&Value, i64) -> Result<bool>,
    ) -> Result<Option<Value>> {
        let View::Array(items) = self.view() else {
            return Ok(None);
        };
        let mut kept = Vec::new();
        for (item, at) in items.iter().zip(0..) {
            if test(item, at)? {
                kept.push(item.clone());
            }
        }
        Ok(Some(kept.into()))
    }

    fn try_find(&self, test: impl FnMut(&Value, i64) -> Result<bool>) -> Result<Option<Value>> {
        let at = usize::try_from(self.try_find_index(test)?);
        Ok(match (self.view(), at) {
            (View::Array(items), Ok(at)) => items.get(at).cloned(),
            _ => None,
        })
    }

    fn try_find_index(&self, mut test: impl FnMut(&Value, i64) -> Result<bool>) -> Result<i64> {
        if let View::Array(items) = self.view() {
            for (item, at) in items.iter().zip(0..) {
                if test(item, at)? {
                    return Ok(at);
                }
            }
        }
        Ok(-1)
    }

    fn constructor_name(&self) -> Option<&'static str> {
        match self.view() {
            View::Undefined | View::Null => None,
            View::Bool(_) => Some("Boolean"),
            View::Number(_) => Some("Number"),
            View::Text(_) => Some("String"),
            View::Array(_) => Some("Array"),
            View::Object(_) => Some("Object"),
        }
    }

    fn type_of(&self) -> &'static str {
        match self.view() {
            View::Undefined => "undefined",
            View::Bool(_) => "boolean",
            View::Number(_) => "number",
            View::Text(_) => "string",
            View::Null | View::Array(_) | View::Object(_) => "object",
        }
    }

    fn key(&self) -> Cow<'_, str> {
        match self.view() {
            View::Text(text) => text,
            _ => self.to_text().into(),
        }
    }

    fn to_text(&self) -> String {
        match self.view() {
            View::Undefined => "undefined".into(),
            View::Null => "null".into(),
            View::Bool(value) => value.to_string(),
            View::Number(number) => js_number_to_string(number),
            View::Text(text) => text.into_owned(),
            View::Array(items) => {
                let items: Vec<String> = items
                    .iter()
                    .map(|item| match item {
                        Value::Null => String::new(),
                        item => item.to_text(),
                    })
                    .collect();
                items.join(",")
            }
            View::Object(_) => "[object Object]".into(),
        }
    }

    fn to_number(&self) -> f64 {
        match self.view() {
            View::Undefined | View::Object(_) => f64::NAN,
            View::Null => 0.0,
            View::Bool(value) => f64::from(u8::from(value)),
            View::Number(number) => number,
            View::Text(text) => parse_number(&text),
            View::Array(_) => parse_number(&self.to_text()),
        }
    }

    fn to_json(&self) -> Option<Value> {
        Some(match self.view() {
            View::Undefined => return None,
            View::Null => Value::Null,
            View::Bool(value) => value.into(),
            View::Number(number) => js_number(number),
            View::Text(text) => text.into_owned().into(),
            View::Array(items) => items.clone().into(),
            View::Object(document) => document.clone().into(),
        })
    }

    fn to_object(&self) -> Document {
        match self.view() {
            View::Object(document) => document.clone(),
            _ => Document::new(),
        }
    }

    fn object(&self) -> Option<Document> {
        match self.view() {
            View::Object(document) => Some(document.clone()),
            _ => None,
        }
    }

    fn to_id(&self) -> Id {
        match self.to_json() {
            Some(Value::Number(number)) if number.is_i64() => {
                Id::Number(number.as_i64().unwrap_or_default())
            }
            _ => Id::Text(self.to_text()),
        }
    }

    fn length(&self) -> Option<usize> {
        match self.view() {
            View::Text(text) => Some(text.encode_utf16().count()),
            View::Array(items) => Some(items.len()),
            View::Object(document) => document.get("length")?.as_u64()?.try_into().ok(),
            _ => None,
        }
    }

    fn includes(&self, item: impl Js) -> bool {
        match (self.view(), item.view()) {
            (View::Text(text), item) => text.contains(item.to_text().as_str()),
            (View::Array(items), item) => items.iter().any(|own| own.is(&item)),
            _ => false,
        }
    }

    fn starts_with(&self, start: impl Js) -> bool {
        matches!(self.view(), View::Text(text) if text.starts_with(&start.to_text()))
    }

    fn ends_with(&self, end: impl Js) -> bool {
        matches!(self.view(), View::Text(text) if text.ends_with(&end.to_text()))
    }

    fn upper_case(&self) -> Option<String> {
        self.as_text().map(|text| text.to_uppercase())
    }

    fn lower_case(&self) -> Option<String> {
        self.as_text().map(|text| text.to_lowercase())
    }

    fn upper_case_in(&self, locale: impl Js) -> Option<String> {
        self.as_text()
            .map(|text| cases::upper(&text, &locale.to_text()))
    }

    fn lower_case_in(&self, locale: impl Js) -> Option<String> {
        self.as_text()
            .map(|text| cases::lower(&text, &locale.to_text()))
    }

    fn trimmed(&self) -> Option<String> {
        self.as_text()
            .map(|text| text.trim_matches(is_space).into())
    }

    fn trimmed_start(&self) -> Option<String> {
        self.as_text()
            .map(|text| text.trim_start_matches(is_space).into())
    }

    fn trimmed_end(&self) -> Option<String> {
        self.as_text()
            .map(|text| text.trim_end_matches(is_space).into())
    }

    fn string(&self) -> Option<String> {
        self.as_text().map(Cow::into_owned)
    }

    fn truthy_or(&self, other: impl Js) -> Option<Value> {
        match self.is_truthy() {
            true => self.to_json(),
            false => other.to_json(),
        }
    }

    fn truthy_and(&self, other: impl Js) -> Option<Value> {
        match self.is_truthy() {
            true => other.to_json(),
            false => self.to_json(),
        }
    }

    fn defined_or(&self, other: impl Js) -> Option<Value> {
        match self.is_nullish() {
            true => other.to_json(),
            false => self.to_json(),
        }
    }

    fn given_or(&self, other: impl Js) -> Option<Value> {
        match self.is_undefined() {
            true => other.to_json(),
            false => self.to_json(),
        }
    }

    fn or_null(&self) -> Value {
        self.to_json().unwrap_or_default()
    }

    fn split(&self, separator: impl Search) -> Option<Value> {
        self.as_text().map(|text| pattern::split(&text, &separator))
    }

    fn found(&self, pattern: &Pattern) -> Option<Value> {
        self.as_text().map(|text| pattern::found(&text, pattern))
    }

    fn replaced(&self, search: impl Search, by: impl Js) -> Option<String> {
        let is_global = search.is_global();
        self.as_text()
            .map(|text| pattern::replace_by_text(&text, &search, is_global, &by.to_text()))
    }

    fn replaced_all(&self, search: impl Search, by: impl Js) -> Option<String> {
        self.as_text()
            .map(|text| pattern::replace_by_text(&text, &search, true, &by.to_text()))
    }

    fn replaced_with<T: Js>(
        &self,
        search: impl Search,
        mut by: impl FnMut(&Found) -> T,
    ) -> Option<String> {
        let is_global = search.is_global();
        self.as_text()
            .map(|text| pattern::replace(&text, &search, is_global, |found| by(found).to_text()))
    }

    fn replaced_all_with<T: Js>(
        &self,
        search: impl Search,
        mut by: impl FnMut(&Found) -> T,
    ) -> Option<String> {
        self.as_text()
            .map(|text| pattern::replace(&text, &search, true, |found| by(found).to_text()))
    }

    fn found_at(&self, pattern: &Pattern) -> f64 {
        let place = self.as_text().and_then(|text| pattern.place_in(&text));
        place.map_or(-1.0, |place| place as f64)
    }

    fn slice(&self, start: impl Js, end: impl Js) -> Option<Value> {
        let range = |length| {
            let start = from_end(&start, 0, length);
            start..from_end(&end, length, length).max(start)
        };
        match self.view() {
            View::Array(items) => Some(items[range(items.len())].to_vec().into()),
            View::Text(text) => {
                let units: Vec<u16> = text.encode_utf16().collect();
                Some(String::from_utf16_lossy(&units[range(units.len())]).into())
            }
            _ => None,
        }
    }

    fn substring(&self, start: impl Js, end: impl Js) -> Option<String> {
        let units: Vec<u16> = self.as_text()?.encode_utf16().collect();
        let place = |number: f64| whole(number).clamp(0.0, units.len() as f64) as usize;
        let start = place(start.to_number());
        let end = match end.is_undefined() {
            true => units.len(),
            false => place(end.to_number()),
        };
        Some(String::from_utf16_lossy(
            &units[start.min(end)..start.max(end)],
        ))
    }

    fn char_at(&self, place: impl Js) -> Option<String> {
        let place = whole(place.to_number());
        self.substring(place, place + 1.0)
    }

    fn char_code_at(&self, place: impl Js) -> f64 {
        let place = whole(place.to_number());
        let text = self.as_text().filter(|_| place >= 0.0);
        let unit = text.and_then(|text| text.encode_utf16().nth(place as usize));
        unit.map_or(f64::NAN, f64::from)
    }

    fn code_point_at(&self, place: impl Js) -> Option<u32> {
        let place = whole(place.to_number());
        let text = self.as_text().filter(|_| place >= 0.0)?;
        let units: Vec<u16> = text.encode_utf16().skip(place as usize).take(2).collect();
        match char::decode_utf16(units.iter().copied()).next()? {
            Ok(letter) => Some(letter.into()),
            Err(half) => Some(half.unpaired_surrogate().into()),
        }
    }

    fn locale_compare(&self, other: impl Js) -> f64 {
        Collator::default().compare(self, other)
    }

    fn index_of(&self, item: impl Js) -> f64 {
        let place = match self.view() {
            View::Array(items) => items.iter().position(|own| own.is(&item)),
            View::Text(text) => text
                .find(&item.to_text())
                .map(|at| text[..at].encode_utf16().count()),
            _ => None,
        };
        place.map_or(-1.0, |place| place as f64)
    }

    fn last_index_of(&self, item: impl Js) -> f64 {
        let place = match self.view() {
            View::Array(items) => items.iter().rposition(|own| own.is(&item)),
            View::Text(text) => text
                .rfind(&item.to_text())
                .map(|at| text[..at].encode_utf16().count()),
            _ => None,
        };
        place.map_or(-1.0, |place| place as f64)
    }

    fn indexes(&self) -> Value {
        let length = self.list().map_or(0, Vec::len);
        (0..length).map(Value::from).collect()
    }

    fn numbered(&self) -> Value {
        let items = self.list().into_iter().flatten().enumerate();
        items.map(|(index, item)| json!([index, item])).collect()
    }

    fn repeated(&self, times: impl Js) -> Option<String> {
        let times = whole(times.to_number()).max(0.0) as usize;
        self.as_text().map(|text| text.repeat(times))
    }

    fn filled(&self, value: impl Js) -> Option<Value> {
        let value = value.to_json().unwrap_or_default();
        self.list().map(|items| vec![value; items.len()].into())
    }

    fn pad_start(&self, length: impl Js, by: impl Js) -> Option<String> {
        let text = self.as_text()?;
        Some(padding(&text, &length, &by) + &text)
    }

    fn pad_end(&self, length: impl Js, by: impl Js) -> Option<String> {
        let text = self.as_text()?;
        let padding = padding(&text, &length, &by);
        Some(text.into_owned() + &padding)
    }

    fn normalized(&self, form: &str) -> Option<String> {
        self.as_text().map(|text| match form {
            "NFD" => text.nfd().collect(),
            "NFKC" => text.nfkc().collect(),
            "NFKD" => text.nfkd().collect(),
            _ => text.nfc().collect(),
        })
    }

    fn order(&self, other: impl Js) -> Option<Ordering> {
        match (self.view(), other.view()) {
            (View::Text(one), View::Text(two)) => Some(one.encode_utf16().cmp(two.encode_utf16())),
            (
                View::Text(_) | View::Array(_) | View::Object(_),
                View::Text(_) | View::Array(_) | View::Object(_),
            ) => {
                let (one, two) = (self.to_text(), other.to_text());
                Some(one.encode_utf16().cmp(two.encode_utf16()))
            }
            _ => self.to_number().partial_cmp(&other.to_number()),
        }
    }

    fn is_below(&self, other: impl Js) -> bool {
        self.order(other).is_some_and(Ordering::is_lt)
    }

    fn is_at_most(&self, other: impl Js) -> bool {
        self.order(other).is_some_and(Ordering::is_le)
    }

    fn is_above(&self, other: impl Js) -> bool {
        self.order(other).is_some_and(Ordering::is_gt)
    }

    fn is_at_least(&self, other: impl Js) -> bool {
        self.order(other).is_some_and(Ordering::is_ge)
    }

    fn sorted(&self, order: impl Fn(&Value, &Value) -> f64) -> Option<Value> {
        self.list().map(|items| {
            let mut items = items.clone();
            sort(&mut items, &order);
            items.into()
        })
    }

    fn try_sorted(&self, order: impl Fn(&Value, &Value) -> Result<f64>) -> Result<Option<Value>> {
        let Some(mut items) = self.list().cloned() else {
            return Ok(None);
        };
        try_sort(&mut items, &order)?;
        Ok(Some(items.into()))
    }

    fn sorted_as_texts(&self) -> Option<Value> {
        self.list().map(|items| {
            let mut items = items.clone();
            items.sort_by_cached_key(|item| item.to_text().encode_utf16().collect::<Vec<_>>());
            items.into()
        })
    }

    fn reversed(&self) -> Option<Value> {
        self.list()
            .map(|items| items.iter().rev().cloned().collect())
    }

    fn at(&self, place: impl Js) -> Option<Value> {
        let place = whole(place.to_number());
        match (self.view(), place < 0.0) {
            (View::Array(items), true) => items.iter().nth_back((-place - 1.0) as usize).cloned(),
            (View::Array(items), false) => items.get(place as usize).cloned(),
            (_, true) => {
                let place = self.length()? as f64 + place;
                self.char_at(place)
                    .filter(|_| place >= 0.0)
                    .map(Value::from)
            }
            (_, false) => {
                let letter = self.char_at(place).filter(|letter| !letter.is_empty());
                letter.map(Value::from)
            }
        }
    }

    fn concat(&self, other: impl Js) -> Option<Value> {
        match self.view() {
            View::Array(items) => {
                let mut items = items.clone();
                match other.view() {
                    View::Array(more) => items.extend_from_slice(more),
                    _ => items.push(other.to_json().unwrap_or_default()),
                }
                Some(items.into())
            }
            View::Text(text) => Some((text.into_owned() + &other.to_text()).into()),
            _ => None,
        }
    }

    fn flat(&self) -> Option<Value> {
        self.list().map(|items| {
            let inner = |item: &Value| match item {
                Value::Array(items) => items.clone(),
                item => vec![item.clone()],
            };
            items.iter().flat_map(inner).collect()
        })
    }

    fn join(&self, separator: &str) -> Option<String> {
        self.list().map(|items| {
            let text = |item: &Value| match item {
                Value::Null => String::new(),
                item => item.to_text(),
            };
            items.iter().map(text).collect::<Vec<_>>().join(separator)
        })
    }

    fn as_text(&self) -> Option<Cow<'_, str>> {
        match self.view() {
            View::Text(text) => Some(text),
            _ => None,
        }
    }

    fn list(&self) -> Option<&Vec<Value>> {
        match self.view() {
            View::Array(items) => Some(items),
            View::Object(object) => kept_items(object),
            _ => None,
        }
    }

    fn has_item(&self, item: impl Js) -> bool {
        match self.view() {
            View::Object(set) => kept_items(set).is_some_and(|items| items.contains(&key(item))),
            _ => false,
        }
    }

    fn each(&self) -> Cow<'_, [Value]> {
        match self.view() {
            View::Array(items) => Cow::Borrowed(items),
            View::Object(set) => Cow::Borrowed(kept_items(set).map_or(&[], Vec::as_slice)),
            View::Text(text) => text
                .chars()
                .map(|letter| letter.to_string().into())
                .collect(),
            _ => Cow::Borrowed(&[]),
        }
    }
}

fn whole(number: f64) -> f64 {
    match number.is_nan() {
        true => 0.0,
        false => number.trunc(),
    }
}

pub(crate) fn from_end(place: &impl Js, default: usize, length: usize) -> usize {
    if place.is_undefined() {
        return default;
    }
    let place = whole(place.to_number());
    let place = match place < 0.0 {
        true => place + length as f64,
        false => place,
    };
    place.clamp(0.0, length as f64) as usize
}

fn padding(text: &str, length: &impl Js, by: &impl Js) -> String {
    let by: Vec<u16> = match by.is_undefined() {
        true => vec![b' '.into()],
        false => by.to_text().encode_utf16().collect(),
    };
    let length = whole(length.to_number()).max(0.0) as usize;
    let missing = length.saturating_sub(text.encode_utf16().count());
    let units: Vec<u16> = by.iter().copied().cycle().take(missing).collect();
    String::from_utf16_lossy(&units)
}

pub fn is_space(letter: char) -> bool {
    letter.is_whitespace() && letter != '\u{85}' || letter == '\u{feff}'
}

fn parse_number(text: &str) -> f64 {
    let text = text.trim_matches(is_space);
    let radix = |digits: &str, radix| {
        digits.chars().try_fold(0.0, |total, digit| {
            let digit = digit.to_digit(radix)?;
            Some(total * f64::from(radix) + f64::from(digit))
        })
    };
    let prefix = text.get(..2).unwrap_or_default().to_ascii_lowercase();
    match (prefix.as_str(), text) {
        (_, "") => 0.0,
        ("0x", _) if text.len() > 2 => radix(&text[2..], 16).unwrap_or(f64::NAN),
        ("0o", _) if text.len() > 2 => radix(&text[2..], 8).unwrap_or(f64::NAN),
        ("0b", _) if text.len() > 2 => radix(&text[2..], 2).unwrap_or(f64::NAN),
        (_, "Infinity" | "+Infinity") => f64::INFINITY,
        (_, "-Infinity") => f64::NEG_INFINITY,
        _ if text.contains(|letter: char| {
            letter.is_ascii_alphabetic() && letter != 'e' && letter != 'E'
        }) =>
        {
            f64::NAN
        }
        _ => text.parse().unwrap_or(f64::NAN),
    }
}

impl Js for View<'_> {
    fn view(&self) -> View<'_> {
        match self {
            Self::Text(text) => View::Text(Cow::Borrowed(text)),
            other => other.clone(),
        }
    }
}

impl Js for Value {
    fn view(&self) -> View<'_> {
        match self {
            Self::Null => View::Null,
            Self::Bool(value) => View::Bool(*value),
            Self::Number(number) => View::Number(number.as_f64().unwrap_or(f64::NAN)),
            Self::String(text) => View::Text(text.into()),
            Self::Array(items) => View::Array(items),
            Self::Object(document) => View::Object(document),
        }
    }
}

impl Js for Vec<Value> {
    fn view(&self) -> View<'_> {
        View::Array(self)
    }
}

impl Js for str {
    fn view(&self) -> View<'_> {
        View::Text(self.into())
    }
}

impl Js for String {
    fn view(&self) -> View<'_> {
        View::Text(self.into())
    }
}

impl Js for bool {
    fn view(&self) -> View<'_> {
        View::Bool(*self)
    }
}

impl Js for Id {
    fn view(&self) -> View<'_> {
        match self {
            Self::Number(number) => View::Number(*number as f64),
            Self::Text(text) => View::Text(text.into()),
        }
    }
}

impl Js for PathSegment {
    fn view(&self) -> View<'_> {
        match self {
            Self::Index(index) => View::Number(*index as f64),
            Self::Key(key) => View::Text(key.into()),
        }
    }
}

impl Js for Locale {
    fn view(&self) -> View<'_> {
        View::Text(self.as_str().into())
    }
}

impl<T: Js> Js for Option<T> {
    fn view(&self) -> View<'_> {
        self.as_ref().map_or(View::Undefined, Js::view)
    }
}

impl<T: Js + ?Sized> Js for &mut T {
    fn view(&self) -> View<'_> {
        (**self).view()
    }
}

impl<T: Js + ?Sized> Js for &T {
    fn view(&self) -> View<'_> {
        T::view(self)
    }
}

impl<T: Js + ?Sized> Js for Arc<T> {
    fn view(&self) -> View<'_> {
        T::view(self)
    }
}

macro_rules! numbers {
    ($($number:ty)+) => {
        $(impl Js for $number {
            fn view(&self) -> View<'_> {
                View::Number(*self as f64)
            }
        })+
    };
}

numbers!(f64 i32 i64 u16 u32 u64 usize);

macro_rules! objects {
    ($($object:ty)+) => {
        $(impl Js for $object {
            fn view(&self) -> View<'_> {
                View::Object(self)
            }
        })+
    };
}

objects!(Document DocumentRef User);

fn name(variant: &impl Serialize) -> View<'static> {
    match serde_json::to_value(variant) {
        Ok(Value::String(name)) => View::Text(name.into()),
        _ => View::Undefined,
    }
}

macro_rules! names {
    ($($variants:ty)+) => {
        $(impl Js for $variants {
            fn view(&self) -> View<'_> {
                name(self)
            }
        })+
    };
}

names!(Api FieldOperation HookOperation IdType Operation);
