use cargohold_contracts::{EntityConfig, PathSegment, SelectOption, Value, json};
use serde::de::DeserializeOwned;

use crate::Js;

pub trait Listed {
    fn listed(&self) -> Value;
}

macro_rules! listed {
    ($($item:ty)+) => {
        $(impl Listed for Vec<$item> {
            fn listed(&self) -> Value {
                json!(self)
            }
        })+
    };
}

listed!(PathSegment SelectOption);

pub fn list_of<T: DeserializeOwned>(list: impl Js) -> Vec<T> {
    let items = list.list().into_iter().flatten();
    items
        .filter_map(|item| serde_json::from_value(item.clone()).ok())
        .collect()
}

pub trait Entities {
    fn collection_slug(&self) -> Option<&str>;
    fn global_slug(&self) -> Option<&str>;
}

impl Entities for EntityConfig {
    fn collection_slug(&self) -> Option<&str> {
        matches!(self, Self::Collection(_)).then(|| self.slug())
    }

    fn global_slug(&self) -> Option<&str> {
        matches!(self, Self::Global(_)).then(|| self.slug())
    }
}
