use cargohold_contracts::{Context, Document, Value};

use crate::{
    Js, View,
    set::{change_kept, key},
    view::from_end,
};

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

    fn with_all_of(mut self, other: impl Js, names: &[&str]) -> Self {
        for name in names {
            if !matches!(other.view(), View::Object(own) if own.contains_key(*name)) {
                self.assign(name, None::<Value>);
            }
        }
        self.with_all(other)
    }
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
            (Self::Array(items), ["length"]) => {
                items.resize(value.to_number() as usize, Self::Null);
            }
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

impl<T: Assign> Assign for Option<&mut T> {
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

    fn append_all(&mut self, items: impl Js) {
        self.append_all_at(&[], items);
    }

    fn append_all_at(&mut self, path: &[&str], items: impl Js) {
        for item in items.list().into_iter().flatten() {
            self.append_at(path, item);
        }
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

impl<T: Append> Append for Option<&mut T> {
    fn append_at(&mut self, path: &[&str], item: impl Js) {
        if let Some(own) = self {
            own.append_at(path, item);
        }
    }
}

pub trait Take {
    fn place_at(&mut self, path: &[&str]) -> Option<&mut Value>;

    fn place(&mut self) -> Option<&mut Value> {
        self.place_at(&[])
    }

    fn list_at(&mut self, path: &[&str]) -> Option<&mut Vec<Value>> {
        self.place_at(path)?.as_array_mut()
    }

    fn take_first(&mut self) -> Option<Value> {
        self.take_first_at(&[])
    }

    fn take_first_at(&mut self, path: &[&str]) -> Option<Value> {
        let items = self.list_at(path)?;
        (!items.is_empty()).then(|| items.remove(0))
    }

    fn take_last(&mut self) -> Option<Value> {
        self.take_last_at(&[])
    }

    fn take_last_at(&mut self, path: &[&str]) -> Option<Value> {
        self.list_at(path)?.pop()
    }

    fn splice(&mut self, start: impl Js, count: impl Js, new: impl Js) -> Option<Value> {
        self.splice_at(&[], start, count, new)
    }

    fn splice_at(
        &mut self,
        path: &[&str],
        start: impl Js,
        count: impl Js,
        new: impl Js,
    ) -> Option<Value> {
        let items = self.list_at(path)?;
        let start = from_end(&start, 0, items.len());
        let rest = items.len() - start;
        let count = match count.is_undefined() {
            true => rest,
            false => (count.to_number().max(0.0) as usize).min(rest),
        };
        let new = new.list().cloned().unwrap_or_default();
        Some(items.splice(start..start + count, new).collect())
    }

    fn add_item(&mut self, item: impl Js) {
        self.add_item_at(&[], item);
    }

    fn add_item_at(&mut self, path: &[&str], item: impl Js) {
        let item = key(item);
        change_kept(self.place_at(path), |items| {
            let is_new = !items.contains(&item);
            if is_new {
                items.push(item);
            }
            is_new
        });
    }

    fn delete_item(&mut self, item: impl Js) -> bool {
        self.delete_item_at(&[], item)
    }

    fn delete_item_at(&mut self, path: &[&str], item: impl Js) -> bool {
        let item = key(item);
        change_kept(self.place_at(path), |items| {
            let count = items.len();
            items.retain(|own| *own != item);
            items.len() < count
        })
    }

    fn clear_items(&mut self) {
        self.clear_items_at(&[]);
    }

    fn clear_items_at(&mut self, path: &[&str]) {
        change_kept(self.place_at(path), |items| {
            items.clear();
            true
        });
    }

    fn rearrange(&mut self, change: impl FnOnce(&Value) -> Option<Value>) -> Option<Value> {
        self.rearrange_at(&[], change)
    }

    fn rearrange_at(
        &mut self,
        path: &[&str],
        change: impl FnOnce(&Value) -> Option<Value>,
    ) -> Option<Value> {
        let items = self.list_at(path)?;
        let list = change(&Value::Array(std::mem::take(items)))?;
        *items = list.list()?.clone();
        Some(list)
    }
}

impl Take for Document {
    fn place_at(&mut self, path: &[&str]) -> Option<&mut Value> {
        let (key, rest) = path.split_first()?;
        self.get_mut(*key)?.place_at(rest)
    }
}

impl Take for Value {
    fn place_at(&mut self, path: &[&str]) -> Option<&mut Value> {
        match (self, path) {
            (own, []) => Some(own),
            (Self::Array(items), [key, rest @ ..]) => {
                items.get_mut(key.parse::<usize>().ok()?)?.place_at(rest)
            }
            (Self::Object(object), path) => object.place_at(path),
            _ => None,
        }
    }
}

impl Take for Option<Value> {
    fn place_at(&mut self, path: &[&str]) -> Option<&mut Value> {
        self.as_mut()?.place_at(path)
    }
}

impl<T: Take> Take for Option<&mut T> {
    fn place_at(&mut self, path: &[&str]) -> Option<&mut Value> {
        self.as_mut()?.place_at(path)
    }
}

pub trait AssignShared {
    fn assign(&self, key: &str, value: impl Js);

    fn assign_at(&self, path: &[&str], value: impl Js);

    fn append_at(&self, path: &[&str], item: impl Js);

    fn take_first_at(&self, path: &[&str]) -> Option<Value>;

    fn take_last_at(&self, path: &[&str]) -> Option<Value>;

    fn splice_at(
        &self,
        path: &[&str],
        start: impl Js,
        count: impl Js,
        new: impl Js,
    ) -> Option<Value>;

    fn rearrange_at(
        &self,
        path: &[&str],
        change: impl FnOnce(&Value) -> Option<Value>,
    ) -> Option<Value>;
}

fn change<T: Default>(
    context: &Context,
    path: &[&str],
    work: impl FnOnce(&mut Value, &[&str]) -> T,
) -> T {
    let Some((key, rest)) = path.split_first() else {
        return T::default();
    };
    let Some(mut value) = context.get(key) else {
        return T::default();
    };
    let result = work(&mut value, rest);
    context.set(*key, value);
    result
}

impl AssignShared for Context {
    fn assign_at(&self, path: &[&str], value: impl Js) {
        match path {
            [key] => self.assign(key, value),
            path => change(self, path, |own, rest| own.assign_at(rest, value)),
        }
    }

    fn append_at(&self, path: &[&str], item: impl Js) {
        change(self, path, |own, rest| own.append_at(rest, item));
    }

    fn take_first_at(&self, path: &[&str]) -> Option<Value> {
        change(self, path, |own, rest| own.take_first_at(rest))
    }

    fn take_last_at(&self, path: &[&str]) -> Option<Value> {
        change(self, path, |own, rest| own.take_last_at(rest))
    }

    fn splice_at(
        &self,
        path: &[&str],
        start: impl Js,
        count: impl Js,
        new: impl Js,
    ) -> Option<Value> {
        change(self, path, |own, rest| {
            own.splice_at(rest, start, count, new)
        })
    }

    fn rearrange_at(
        &self,
        path: &[&str],
        work: impl FnOnce(&Value) -> Option<Value>,
    ) -> Option<Value> {
        change(self, path, |own, rest| own.rearrange_at(rest, work))
    }

    fn assign(&self, key: &str, value: impl Js) {
        match value.to_json() {
            Some(value) => self.set(key, value),
            None => {
                self.remove(key);
            }
        }
    }
}
