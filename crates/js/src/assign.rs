use cargohold_contracts::{Context, Document};

use crate::Js;

pub trait Assign: Sized {
    fn assign(&mut self, key: &str, value: impl Js);

    fn with(mut self, key: &str, value: impl Js) -> Self {
        self.assign(key, value);
        self
    }

    fn with_all(self, other: impl Js) -> Self;
}

impl Assign for Document {
    fn assign(&mut self, key: &str, value: impl Js) {
        match value.to_json() {
            Some(value) => self.insert(key.into(), value),
            None => self.shift_remove(key),
        };
    }

    fn with_all(mut self, other: impl Js) -> Self {
        if let crate::View::Object(other) = other.view() {
            self.extend(
                other
                    .iter()
                    .map(|(key, value)| (key.clone(), value.clone())),
            );
        }
        self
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
