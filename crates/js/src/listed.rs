use cargohold_contracts::{
    Access, BulkError, EntityConfig, LocaleConfig, PathSegment, SelectOption, Value, json,
};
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

listed!(BulkError LocaleConfig PathSegment SelectOption);

pub fn list_of<T: DeserializeOwned>(list: impl Js) -> Vec<T> {
    let items = list.list().into_iter().flatten();
    items
        .filter_map(|item| serde_json::from_value(item.clone()).ok())
        .collect()
}

pub fn locales_of(locales: &[LocaleConfig], list: impl Js) -> Vec<LocaleConfig> {
    let items = list.list().into_iter().flatten();
    items
        .filter_map(|item| locales.iter().find(|locale| item["code"].is(&locale.code)))
        .cloned()
        .collect()
}

pub fn access_value(access: &Access) -> Value {
    match access {
        Access::Allow => true.into(),
        Access::Deny => false.into(),
        Access::Where(filter) => json!(filter),
    }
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
