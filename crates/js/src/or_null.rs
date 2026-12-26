use std::ops::Deref;

use cargohold_contracts::Value;
use serde::Serialize;

use crate::{Js, Key, Prop, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct OrNull<T>(pub Option<T>);

impl<T> Deref for OrNull<T> {
    type Target = Option<T>;

    fn deref(&self) -> &Option<T> {
        &self.0
    }
}

impl<'a, T: Prop<'a>> Prop<'a> for OrNull<T> {
    fn prop<'k>(self, key: impl Into<Key<'k>>) -> Option<&'a Value> {
        self.0.prop(key)
    }
}

impl<T: Js> Js for OrNull<T> {
    fn view(&self) -> View<'_> {
        self.0.as_ref().map_or(View::Null, Js::view)
    }
}
