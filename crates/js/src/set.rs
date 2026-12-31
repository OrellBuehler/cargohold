use cargohold_contracts::{Document, Value};
use indexmap::{IndexMap, IndexSet};
use serde_json::json;

use crate::{Assign, Js, join_lists, prop::Prop};

const KEPT_SET: &str = "[[Set]]";

pub(crate) fn kept_items(object: &Document) -> Option<&Vec<Value>> {
    object.get(KEPT_SET)?.as_array()
}

pub(crate) fn change_kept(
    set: Option<&mut Value>,
    change: impl FnOnce(&mut Vec<Value>) -> bool,
) -> bool {
    let Some(set) = set.and_then(Value::as_object_mut) else {
        return false;
    };
    let Some(items) = set.get_mut(KEPT_SET).and_then(Value::as_array_mut) else {
        return false;
    };
    let is_changed = change(items);
    let size = items.len();
    set.insert("size".into(), size.into());
    is_changed
}

fn items(list: impl Js) -> impl Iterator<Item = Value> {
    let items = match join_lists([list.to_json()]) {
        Value::Array(items) => items,
        _ => Vec::new(),
    };
    items.into_iter()
}

pub(crate) fn key(value: impl Js) -> Value {
    value.to_json().unwrap_or_default()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Set(IndexSet<Value>);

impl Set {
    pub fn new(list: impl Js) -> Self {
        Self(items(list).map(key).collect())
    }

    pub fn add(&mut self, item: impl Js) {
        self.0.insert(key(item));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn contains(&self, item: impl Js) -> bool {
        self.0.contains(&key(item))
    }

    pub fn delete(&mut self, item: impl Js) -> bool {
        self.0.shift_remove(&key(item))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn kept(&self) -> Value {
        json!({ KEPT_SET: self.values(), "size": self.len() })
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn values(&self) -> Value {
        self.0.iter().cloned().collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Map {
    missing: IndexSet<Value>,
    values: IndexMap<Value, Value>,
}

impl Map {
    pub fn new(pairs: impl Js) -> Self {
        let mut map = Self::default();
        for pair in items(pairs) {
            map.set(pair.prop(0), pair.prop(1));
        }
        map
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn contains(&self, name: impl Js) -> bool {
        self.values.contains_key(&key(name))
    }

    pub fn delete(&mut self, name: impl Js) -> bool {
        let name = key(name);
        self.missing.shift_remove(&name);
        self.values.shift_remove(&name).is_some()
    }

    pub fn entries(&self) -> Value {
        let own = |name| pair(name, self.get(name));
        self.values.keys().map(own).collect()
    }

    pub fn entries_mut(&mut self) -> impl Iterator<Item = (&Value, &mut Value)> {
        self.values.iter_mut()
    }

    pub fn get(&self, name: impl Js) -> Option<&Value> {
        let name = key(name);
        self.values
            .get(&name)
            .filter(|_| !self.missing.contains(&name))
    }

    pub fn get_mut(&mut self, name: impl Js) -> Option<&mut Value> {
        let name = key(name);
        self.values
            .get_mut(&name)
            .filter(|_| !self.missing.contains(&name))
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    pub fn keys(&self) -> Value {
        self.values.keys().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.values.len()
    }

    pub fn set(&mut self, name: impl Js, value: impl Js) {
        let name = key(name);
        match value.is_undefined() {
            true => self.missing.insert(name.clone()),
            false => self.missing.shift_remove(&name),
        };
        self.values.insert(name, key(value));
    }

    pub fn values(&self) -> Value {
        self.values.values().cloned().collect()
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Value> {
        self.values.values_mut()
    }
}

pub fn from_entries(pairs: impl Js) -> Document {
    let mut object = Document::new();
    for pair in items(pairs) {
        object.assign(&pair.prop(0).to_text(), pair.prop(1));
    }
    object
}

pub fn pair(name: impl Js, value: impl Js) -> Value {
    [Some(key(name)), value.to_json()]
        .into_iter()
        .flatten()
        .collect()
}
