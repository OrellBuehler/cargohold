use cargohold_contracts::{Document, Value};
use indexmap::{IndexMap, IndexSet};

use crate::{Js, assign::put, join_lists, prop::Prop};

fn items(list: impl Js) -> impl Iterator<Item = Value> {
    let items = match join_lists([list.to_json()]) {
        Value::Array(items) => items,
        _ => Vec::new(),
    };
    items.into_iter()
}

fn key(value: impl Js) -> Value {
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

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn values(&self) -> Value {
        self.0.iter().cloned().collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Map(IndexMap<Value, Value>);

impl Map {
    pub fn new(pairs: impl Js) -> Self {
        let pair = |pair: Value| (key(pair.prop(0)), key(pair.prop(1)));
        Self(items(pairs).map(pair).collect())
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn contains(&self, name: impl Js) -> bool {
        self.0.contains_key(&key(name))
    }

    pub fn delete(&mut self, name: impl Js) -> bool {
        self.0.shift_remove(&key(name)).is_some()
    }

    pub fn entries(&self) -> Value {
        let pair = |(key, value): (&Value, &Value)| Value::Array(vec![key.clone(), value.clone()]);
        self.0.iter().map(pair).collect()
    }

    pub fn entries_mut(&mut self) -> impl Iterator<Item = (&Value, &mut Value)> {
        self.0.iter_mut()
    }

    pub fn get(&self, name: impl Js) -> Option<&Value> {
        self.0.get(&key(name))
    }

    pub fn get_mut(&mut self, name: impl Js) -> Option<&mut Value> {
        self.0.get_mut(&key(name))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn keys(&self) -> Value {
        self.0.keys().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn set(&mut self, name: impl Js, value: impl Js) {
        self.0.insert(key(name), key(value));
    }

    pub fn values(&self) -> Value {
        self.0.values().cloned().collect()
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Value> {
        self.0.values_mut()
    }
}

pub fn from_entries(pairs: impl Js) -> Document {
    let mut object = Document::new();
    for pair in items(pairs) {
        put(&mut object, &pair.prop(0).to_text(), key(pair.prop(1)));
    }
    object
}
