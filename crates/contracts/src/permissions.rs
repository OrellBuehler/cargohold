use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

use crate::Where;

#[derive(Clone, Debug, PartialEq)]
pub enum AllOr<T> {
    All,
    Some(T),
}

impl<T: Default> Default for AllOr<T> {
    fn default() -> Self {
        Self::Some(T::default())
    }
}

impl<T: Serialize> Serialize for AllOr<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::All => serializer.serialize_bool(true),
            Self::Some(value) => value.serialize(serializer),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for AllOr<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw<T> {
            Flag(bool),
            Value(T),
        }

        match Raw::deserialize(deserializer)? {
            Raw::Flag(true) => Ok(Self::All),
            Raw::Flag(false) => Err(D::Error::custom("expected true or an object")),
            Raw::Value(value) => Ok(Self::Some(value)),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Permitted {
    #[default]
    No,
    Yes,
    Where(Where),
}

impl From<bool> for Permitted {
    fn from(is_permitted: bool) -> Self {
        if is_permitted { Self::Yes } else { Self::No }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum RawPermitted {
    Flag(bool),
    Where {
        permission: bool,
        #[serde(rename = "where")]
        filter: Where,
    },
}

impl Serialize for Permitted {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::No => RawPermitted::Flag(false),
            Self::Yes => RawPermitted::Flag(true),
            Self::Where(filter) => RawPermitted::Where {
                permission: true,
                filter: filter.clone(),
            },
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Permitted {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match RawPermitted::deserialize(deserializer)? {
            RawPermitted::Flag(is_permitted) => is_permitted.into(),
            RawPermitted::Where { permission, filter } if permission => Self::Where(filter),
            RawPermitted::Where { .. } => Self::No,
        })
    }
}

macro_rules! permissions {
    ($(pub struct $name:ident { $($flag:ident)+; $ty:ty; $($field:ident: $field_ty:ty,)+ })+) => {
        $(
            #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
            #[serde(rename_all = "camelCase", default)]
            pub struct $name {
                $(#[serde(skip_serializing_if = "is_default")] pub $flag: $ty,)+
                $(#[serde(skip_serializing_if = "Option::is_none")] pub $field: Option<AllOr<$field_ty>>,)+
            }
        )+
    };
}

fn is_default<T: Default + PartialEq>(permission: &T) -> bool {
    *permission == T::default()
}

permissions! {
    pub struct CollectionPermissions {
        create delete read read_versions unlock update validate; Permitted;
        fields: FieldsPermissions,
    }

    pub struct GlobalPermissions {
        read read_versions update validate; Permitted;
        fields: FieldsPermissions,
    }

    pub struct FieldPermissions {
        create read update validate; bool;
        blocks: BlocksPermissions,
        fields: FieldsPermissions,
    }

    pub struct BlockPermissions {
        create read update validate; bool;
        fields: FieldsPermissions,
    }
}

pub type FieldsPermissions = IndexMap<String, AllOr<FieldPermissions>>;
pub type BlocksPermissions = IndexMap<String, AllOr<BlockPermissions>>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Permissions {
    #[serde(skip_serializing_if = "is_default")]
    pub can_access_admin: bool,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub collections: IndexMap<String, CollectionPermissions>,
    #[serde(skip_serializing_if = "IndexMap::is_empty")]
    pub globals: IndexMap<String, GlobalPermissions>,
}

#[cfg(test)]
mod tests {
    use serde_json::{from_value, json, to_value};

    use super::*;

    #[test]
    fn permissions_keep_payloads_shape() {
        let value = json!({
            "canAccessAdmin": true,
            "collections": {
                "posts": {
                    "create": true,
                    "read": { "permission": true, "where": { "title": { "equals": "a" } } },
                    "fields": {
                        "title": true,
                        "meta": { "read": true, "fields": { "a": true } },
                        "layout": {
                            "read": true,
                            "blocks": { "text": { "read": true, "fields": {} } },
                        },
                    },
                },
                "drafts": { "read": true },
                "pages": { "read": true, "fields": true },
            },
        });
        let permissions: Permissions = from_value(value.clone()).unwrap();
        assert_eq!(permissions.collections["pages"].fields, Some(AllOr::All));
        assert_eq!(permissions.collections["drafts"].create, Permitted::No);
        assert_eq!(to_value(permissions).unwrap(), value);
    }
}
