use serde::{Serialize, Serializer};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Toggle<T> {
    #[default]
    Unset,
    Disabled,
    Enabled(T),
}

impl<T> Toggle<T> {
    pub fn get(&self) -> Option<&T> {
        match self {
            Self::Enabled(value) => Some(value),
            Self::Unset | Self::Disabled => None,
        }
    }

    pub fn get_mut(&mut self) -> Option<&mut T> {
        match self {
            Self::Enabled(value) => Some(value),
            Self::Unset | Self::Disabled => None,
        }
    }

    pub fn is_unset(&self) -> bool {
        matches!(self, Self::Unset)
    }

    pub fn is_disabled(&self) -> bool {
        matches!(self, Self::Disabled)
    }

    pub fn is_enabled(&self) -> bool {
        matches!(self, Self::Enabled(_))
    }
}

impl<T: Default> From<bool> for Toggle<T> {
    fn from(enabled: bool) -> Self {
        if enabled {
            Self::Enabled(T::default())
        } else {
            Self::Disabled
        }
    }
}

impl<T: Serialize> Serialize for Toggle<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Unset => serializer.serialize_none(),
            Self::Disabled => serializer.serialize_bool(false),
            Self::Enabled(value) => value.serialize(serializer),
        }
    }
}

macro_rules! toggles {
    ($($ty:ty),+ $(,)?) => {
        $(impl From<$ty> for $crate::Toggle<$ty> {
            fn from(value: $ty) -> Self {
                Self::Enabled(value)
            }
        })+
    };
}

pub(crate) use toggles;
