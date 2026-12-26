use std::ops::Deref;

use serde::Serialize;

use crate::{Js, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct OrNull<T>(pub Option<T>);

impl<T> Deref for OrNull<T> {
    type Target = Option<T>;

    fn deref(&self) -> &Option<T> {
        &self.0
    }
}

impl<T: Js> Js for OrNull<T> {
    fn view(&self) -> View<'_> {
        self.0.as_ref().map_or(View::Null, Js::view)
    }
}
