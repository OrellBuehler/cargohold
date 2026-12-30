use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{Arc, LazyLock, PoisonError, RwLock},
};

use cargohold_contracts::{Document, DocumentRef, User, Value};

static LETTERS: LazyLock<RwLock<HashMap<u16, &'static Value>>> = LazyLock::new(RwLock::default);

fn letter(text: &str, index: usize) -> Option<&'static Value> {
    let unit = text.encode_utf16().nth(index)?;
    let known = LETTERS.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(letter) = known.get(&unit) {
        return Some(letter);
    }
    drop(known);
    let mut known = LETTERS.write().unwrap_or_else(PoisonError::into_inner);
    let new = || Box::leak(Box::new(String::from_utf16_lossy(&[unit]).into()));
    Some(known.entry(unit).or_insert_with(|| new()))
}

pub enum Key<'k> {
    Index(usize),
    Name(&'k str),
}

impl From<i64> for Key<'_> {
    fn from(index: i64) -> Self {
        usize::try_from(index).map_or(Self::Name(""), Self::Index)
    }
}

impl From<f64> for Key<'_> {
    fn from(index: f64) -> Self {
        match index >= 0.0 && index.fract() == 0.0 {
            true => Self::Index(index as usize),
            false => Self::Name(""),
        }
    }
}

impl<'k> From<&'k str> for Key<'k> {
    fn from(name: &'k str) -> Self {
        Self::Name(name)
    }
}

impl<'k> From<&'k Cow<'_, str>> for Key<'k> {
    fn from(name: &'k Cow<'_, str>) -> Self {
        Self::Name(name)
    }
}

impl<'k> From<&'k String> for Key<'k> {
    fn from(name: &'k String) -> Self {
        Self::Name(name)
    }
}

pub trait Prop<'a>: Sized {
    fn prop<'k>(self, key: impl Into<Key<'k>>) -> Option<&'a Value>;

    fn has(self, name: &str) -> bool {
        self.prop(name).is_some()
    }
}

impl<'a> Prop<'a> for &'a Value {
    fn prop<'k>(self, key: impl Into<Key<'k>>) -> Option<&'a Value> {
        match (self, key.into()) {
            (Value::Object(document), Key::Name(name)) => document.get(name),
            (Value::Object(document), Key::Index(index)) => document.get(&index.to_string()),
            (Value::Array(items), Key::Index(index)) => items.get(index),
            (Value::Array(items), Key::Name(name)) => items.get(name.parse::<usize>().ok()?),
            (Value::String(text), Key::Index(index)) => letter(text, index),
            (Value::String(text), Key::Name(name)) => letter(text, name.parse().ok()?),
            _ => None,
        }
    }
}

impl<'a> Prop<'a> for &'a Document {
    fn prop<'k>(self, key: impl Into<Key<'k>>) -> Option<&'a Value> {
        match key.into() {
            Key::Name(name) => self.get(name),
            Key::Index(index) => self.get(&index.to_string()),
        }
    }
}

impl<'a> Prop<'a> for &'a Vec<Value> {
    fn prop<'k>(self, key: impl Into<Key<'k>>) -> Option<&'a Value> {
        match key.into() {
            Key::Name(name) => self.get(name.parse::<usize>().ok()?),
            Key::Index(index) => self.get(index),
        }
    }
}

macro_rules! documents {
    ($($type:ty)+) => {
        $(impl<'a> Prop<'a> for &'a $type {
            fn prop<'k>(self, key: impl Into<Key<'k>>) -> Option<&'a Value> {
                <&Document>::prop(self, key)
            }
        })+
    };
}

documents!(DocumentRef User);

impl<'a, T> Prop<'a> for &'a Arc<T>
where
    &'a T: Prop<'a>,
{
    fn prop<'k>(self, key: impl Into<Key<'k>>) -> Option<&'a Value> {
        <&T>::prop(self, key)
    }
}

impl<'a, T: Prop<'a>> Prop<'a> for Option<T> {
    fn prop<'k>(self, key: impl Into<Key<'k>>) -> Option<&'a Value> {
        self?.prop(key)
    }
}

impl<'a, T> Prop<'a> for &'a Option<T>
where
    &'a T: Prop<'a>,
{
    fn prop<'k>(self, key: impl Into<Key<'k>>) -> Option<&'a Value> {
        self.as_ref()?.prop(key)
    }
}
