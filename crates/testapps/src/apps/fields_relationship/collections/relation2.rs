use cargohold::Collection;

use crate::apps::fields_relationship::base_fields;

pub fn relation2() -> Collection {
    Collection::new("relation-two")
        .field(base_fields::name())
        .versions(false)
}
