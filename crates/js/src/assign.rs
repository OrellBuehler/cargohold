use cargohold_contracts::{Context, Document, Value};

use crate::{Js, View};

pub trait Assign: Sized {
    fn assign(&mut self, key: &str, value: impl Js) {
        self.assign_at(&[key], value);
    }

    fn assign_at(&mut self, path: &[&str], value: impl Js);

    fn with(mut self, key: &str, value: impl Js) -> Self {
        self.assign(key, value);
        self
    }

    fn with_all(self, other: impl Js) -> Self;
}

fn index(key: &str) -> Option<u32> {
    let index: u32 = key.parse().ok()?;
    (index != u32::MAX && index.to_string() == key).then_some(index)
}

pub(crate) fn put(object: &mut Document, key: &str, value: Value) {
    let own = index(key);
    if own.is_none() || object.contains_key(key) {
        object.insert(key.into(), value);
        return;
    }
    let is_before = |other: &String| index(other).is_some_and(|other| Some(other) < own);
    let at = object.keys().take_while(|other| is_before(other)).count();
    object.shift_insert(at, key.into(), value);
}

impl Assign for Document {
    fn assign(&mut self, key: &str, value: impl Js) {
        match value.to_json() {
            Some(value) => put(self, key, value),
            None => {
                self.shift_remove(key);
            }
        }
    }

    fn assign_at(&mut self, path: &[&str], value: impl Js) {
        match path {
            [] => {}
            [key] => self.assign(key, value),
            [key, rest @ ..] => {
                if let Some(inner) = self.get_mut(*key) {
                    inner.assign_at(rest, value);
                }
            }
        }
    }

    fn with_all(mut self, other: impl Js) -> Self {
        if let View::Object(other) = other.view() {
            for (key, value) in other {
                put(&mut self, key, value.clone());
            }
        }
        self
    }
}

impl Assign for Value {
    fn assign_at(&mut self, path: &[&str], value: impl Js) {
        match (self, path) {
            (Self::Object(object), path) => object.assign_at(path, value),
            (Self::Array(items), [key, rest @ ..]) => {
                let Ok(index) = key.parse::<usize>() else {
                    return;
                };
                if index >= items.len() {
                    items.resize(index + 1, Self::Null);
                }
                match rest {
                    [] => items[index] = value.to_json().unwrap_or_default(),
                    rest => items[index].assign_at(rest, value),
                }
            }
            _ => {}
        }
    }

    fn with_all(self, other: impl Js) -> Self {
        match self {
            Self::Object(object) => object.with_all(other).into(),
            other => other,
        }
    }
}

impl Assign for Option<Value> {
    fn assign_at(&mut self, path: &[&str], value: impl Js) {
        if let Some(own) = self {
            own.assign_at(path, value);
        }
    }

    fn with_all(self, other: impl Js) -> Self {
        self.map(|own| own.with_all(other))
    }
}

impl Assign for Option<&mut Value> {
    fn assign_at(&mut self, path: &[&str], value: impl Js) {
        if let Some(own) = self {
            own.assign_at(path, value);
        }
    }

    fn with_all(self, _other: impl Js) -> Self {
        self
    }
}

pub trait Append {
    fn append(&mut self, item: impl Js) {
        self.append_at(&[], item);
    }

    fn append_at(&mut self, path: &[&str], item: impl Js);
}

impl Append for Document {
    fn append_at(&mut self, path: &[&str], item: impl Js) {
        if let [key, rest @ ..] = path
            && let Some(inner) = self.get_mut(*key)
        {
            inner.append_at(rest, item);
        }
    }
}

impl Append for Value {
    fn append_at(&mut self, path: &[&str], item: impl Js) {
        match (self, path) {
            (Self::Array(items), []) => items.push(item.to_json().unwrap_or_default()),
            (Self::Object(object), path) => object.append_at(path, item),
            (Self::Array(items), [key, rest @ ..]) => {
                let index = key.parse::<usize>().ok();
                if let Some(inner) = index.and_then(|index| items.get_mut(index)) {
                    inner.append_at(rest, item);
                }
            }
            _ => {}
        }
    }
}

impl Append for Option<Value> {
    fn append_at(&mut self, path: &[&str], item: impl Js) {
        if let Some(own) = self {
            own.append_at(path, item);
        }
    }
}

impl Append for Option<&mut Value> {
    fn append_at(&mut self, path: &[&str], item: impl Js) {
        if let Some(own) = self {
            own.append_at(path, item);
        }
    }
}

pub trait AssignShared {
    fn assign(&self, key: &str, value: impl Js);
}

impl AssignShared for Context {
    fn assign(&self, key: &str, value: impl Js) {
        match value.to_json() {
            Some(value) => self.set(key, value),
            None => {
                self.remove(key);
            }
        }
    }
}
