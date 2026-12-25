use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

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

macro_rules! permissions {
    ($($(#[$meta:meta])* pub struct $name:ident { $($flag:ident,)+ ; $($(#[$attr:meta])* $field:ident: $ty:ty,)* })+) => {
        $(
            $(#[$meta])*
            #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
            #[serde(rename_all = "camelCase", default)]
            pub struct $name {
                $(#[serde(skip_serializing_if = "std::ops::Not::not")] pub $flag: bool,)+
                $($(#[$attr])* pub $field: $ty,)*
            }
        )+
    };
}

permissions! {
    pub struct Permissions {
        can_access_admin,;
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        collections: IndexMap<String, CollectionPermissions>,
        #[serde(skip_serializing_if = "IndexMap::is_empty")]
        globals: IndexMap<String, GlobalPermissions>,
    }

    pub struct CollectionPermissions {
        create, delete, read, read_versions, unlock, update, validate,;
        fields: AllOr<FieldsPermissions>,
    }

    pub struct GlobalPermissions {
        read, read_versions, update, validate,;
        fields: AllOr<FieldsPermissions>,
    }

    pub struct FieldPermissions {
        create, read, update, validate,;
        #[serde(skip_serializing_if = "Option::is_none")]
        blocks: Option<AllOr<IndexMap<String, AllOr<BlockPermissions>>>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        fields: Option<AllOr<FieldsPermissions>>,
    }
}

pub type FieldsPermissions = IndexMap<String, AllOr<FieldPermissions>>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlockPermissions {
    pub fields: AllOr<FieldsPermissions>,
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
                    "read": true,
                    "fields": { "title": true, "meta": { "read": true, "fields": { "a": true } } },
                },
                "pages": { "read": true, "fields": true },
            },
        });
        let permissions: Permissions = from_value(value.clone()).unwrap();
        assert_eq!(permissions.collections["pages"].fields, AllOr::All);
        assert_eq!(to_value(permissions).unwrap(), value);
    }
}
