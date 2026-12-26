pub trait When: Sized {
    fn when(self, condition: bool, change: impl FnOnce(Self) -> Self) -> Self {
        match condition {
            true => change(self),
            false => self,
        }
    }

    fn when_some<V>(self, value: Option<V>, change: impl FnOnce(Self, V) -> Self) -> Self {
        match value {
            Some(value) => change(self, value),
            None => self,
        }
    }
}

impl<T> When for T {}
