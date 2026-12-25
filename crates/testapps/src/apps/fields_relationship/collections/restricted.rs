use cargohold::{Collection, CollectionAdmin};

use crate::apps::fields_relationship::base_fields;

pub fn restricted() -> Collection {
    Collection::new("relation-restricted")
        .create_access(|_| false)
        .read_access(|_| false)
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(base_fields::name())
        .versions(false)
}
