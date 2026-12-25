use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use cargohold_contracts::{Document, DocumentRef, FieldHookOutput, PathSegment, Value};
use cargohold_fields::js::is_truthy;

use super::nodes;
use crate::join::tick;

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone)]
pub(super) struct Shared(Arc<Mutex<(Arc<Document>, u64)>>);

impl Shared {
    pub fn new(document: Document) -> Self {
        Self(Arc::new(Mutex::new((Arc::new(document), 0))))
    }

    pub fn snapshot(&self) -> Arc<Document> {
        lock(&self.0).0.clone()
    }

    pub fn version(&self) -> u64 {
        lock(&self.0).1
    }

    pub fn take(&self) -> Document {
        Arc::unwrap_or_clone(std::mem::take(&mut lock(&self.0).0))
    }

    fn change<R>(&self, change: impl FnOnce(&mut Document) -> R) -> R {
        let mut state = lock(&self.0);
        state.1 += 1;
        change(Arc::make_mut(&mut state.0))
    }

    fn set_path(&self, path: &str, value: Option<Value>) {
        let (parents, name) = path.rsplit_once('.').unwrap_or(("", path));
        self.change(|document| {
            let mut level = document;
            let mut segments = parents.split('.').filter(|segment| !segment.is_empty());
            while let Some(key) = segments.next() {
                let mut next = level.entry(key).or_insert(Value::Null);
                while let Value::Array(items) = next {
                    let index = segments.next().and_then(|index| index.parse().ok());
                    let Some(item) = index.and_then(|index: usize| items.get_mut(index)) else {
                        return;
                    };
                    next = item;
                }
                if !next.is_object() {
                    *next = Document::new().into();
                }
                let Value::Object(child) = next else { return };
                level = child;
            }
            put(level, name, value);
        });
    }
}

fn put(document: &mut Document, name: &str, value: Option<Value>) {
    match value {
        Some(value) => {
            document.insert(name.into(), value);
        }
        None => {
            document.shift_remove(name);
        }
    }
}

fn find<'a>(document: &'a Document, path: &[PathSegment]) -> Option<&'a Document> {
    let Some((first, rest)) = path.split_first() else {
        return Some(document);
    };
    let PathSegment::Key(key) = first else {
        return None;
    };
    let mut value = document.get(key)?;
    for segment in rest {
        value = match segment {
            PathSegment::Key(key) => value.get(key)?,
            PathSegment::Index(index) => value.get(index)?,
        };
    }
    value.as_object()
}

fn find_mut<'a>(document: &'a mut Document, path: &[PathSegment]) -> Option<&'a mut Document> {
    let Some((first, rest)) = path.split_first() else {
        return Some(document);
    };
    let PathSegment::Key(key) = first else {
        return None;
    };
    let mut value = document.get_mut(key)?;
    for segment in rest {
        value = match segment {
            PathSegment::Key(key) => value.get_mut(key)?,
            PathSegment::Index(index) => value.get_mut(index)?,
        };
    }
    value.as_object_mut()
}

#[derive(Clone)]
pub(super) struct Place {
    root: Shared,
    path: Vec<PathSegment>,
}

impl Place {
    pub fn root(root: &Shared) -> Self {
        Self {
            root: root.clone(),
            path: Vec::new(),
        }
    }

    pub fn child(&self, name: &str) -> Self {
        let mut path = Vec::with_capacity(self.path.len() + 2);
        path.extend_from_slice(&self.path);
        path.push(name.into());
        Self {
            root: self.root.clone(),
            path,
        }
    }

    pub fn row(&self, name: &str, index: usize) -> Self {
        let mut row = self.child(name);
        row.path.push(index.into());
        row
    }

    pub fn below(&self, path: impl IntoIterator<Item = PathSegment>) -> Self {
        Self {
            root: self.root.clone(),
            path: self.path.iter().cloned().chain(path).collect(),
        }
    }

    pub fn snapshot(&self) -> Arc<Document> {
        self.root.snapshot()
    }

    pub fn reference(&self) -> DocumentRef {
        DocumentRef::at_path(self.root.snapshot(), self.path.iter().cloned())
    }

    pub fn version(&self) -> u64 {
        self.root.version()
    }

    pub fn read<R>(&self, read: impl FnOnce(&Document) -> R) -> R {
        let document = self.root.snapshot();
        match find(&document, &self.path) {
            Some(document) => read(document),
            None => read(&Document::new()),
        }
    }

    pub fn each_node(&self, mut visit: impl FnMut(&Document, &[usize])) {
        self.read(|value| nodes::each(value, &mut visit));
    }

    pub fn with<R>(&self, name: &str, read: impl FnOnce(Option<&Value>) -> R) -> R {
        self.read(|document| read(document.get(name)))
    }

    pub fn get(&self, name: &str) -> Option<Value> {
        self.with(name, |value| value.cloned())
    }

    pub fn has(&self, name: &str) -> bool {
        self.with(name, |value| value.is_some())
    }

    pub fn change<R>(&self, change: impl FnOnce(&mut Document) -> R) -> Option<R> {
        self.root
            .change(|document| find_mut(document, &self.path).map(change))
    }

    pub fn set(&self, name: &str, value: impl Into<Value>) {
        let value = value.into();
        self.change(|document| document.insert(name.into(), value));
    }

    pub fn remove(&self, name: &str) {
        if self.has(name) {
            self.change(|document| document.shift_remove(name));
        }
    }

    pub async fn apply(&self, name: &str, output: FieldHookOutput) {
        self.apply_neighbours(output.data, output.sibling_data);
        tick().await;
        if let Some(value) = output.value {
            self.set(name, value);
        }
    }

    pub fn apply_neighbours(
        &self,
        data: Vec<(String, Option<Value>)>,
        sibling_data: Vec<(String, Option<Value>)>,
    ) {
        for (path, value) in data {
            self.root.set_path(&path, value);
        }
        for (name, value) in sibling_data {
            self.change(|document| put(document, &name, value));
        }
    }

    pub fn fill_object(&self, name: &str) {
        if !self.with(name, |value| value.is_some_and(Value::is_object)) {
            self.set(name, Document::new());
        }
    }
}

pub(super) fn child_ref(document: &DocumentRef, name: &str) -> DocumentRef {
    let segments = document.path().iter().cloned();
    DocumentRef::at_path(document.root().clone(), segments.chain([name.into()]))
}

pub(super) fn row_ref(document: &DocumentRef, name: &str, index: usize) -> DocumentRef {
    let segments = document.path().iter().cloned();
    let below = [name.into(), index.into()];
    DocumentRef::at_path(document.root().clone(), segments.chain(below))
}

pub(super) fn empty_ref() -> DocumentRef {
    DocumentRef::new(Arc::default())
}

pub(super) fn stored_row(document: &DocumentRef, name: &str, row: &Document) -> DocumentRef {
    let id = row.get("id").filter(|id| is_truthy(Some(id)));
    let rows = document.get(name).and_then(Value::as_array);
    id.zip(rows)
        .and_then(|(id, rows)| rows.iter().position(|row| row.get("id") == Some(id)))
        .map_or_else(empty_ref, |index| row_ref(document, name, index))
}

pub(super) fn stored_block(document: &DocumentRef, name: &str, row: &Document) -> DocumentRef {
    let stored = stored_row(document, name, row);
    match row.get("blockType").filter(|kind| is_truthy(Some(kind))) {
        Some(kind) if stored.get("blockType") != Some(kind) => empty_ref(),
        _ => stored,
    }
}

pub(super) fn rows<T>(place: &Place, name: &str, mut read: impl FnMut(&Document) -> T) -> Vec<T> {
    let empty = Document::new();
    place.with(name, |rows| {
        let rows = rows.and_then(Value::as_array).into_iter().flatten();
        rows.map(|row| read(row.as_object().unwrap_or(&empty)))
            .collect()
    })
}

pub(super) fn strip_rows(place: &Place, name: &str) {
    let is_clean = place.with(name, |rows| {
        rows.and_then(Value::as_array)
            .is_none_or(|rows| rows.iter().all(Value::is_object))
    });
    if !is_clean {
        place.change(|document| {
            if let Some(Value::Array(rows)) = document.get_mut(name) {
                rows.retain(Value::is_object);
            }
        });
    }
}
