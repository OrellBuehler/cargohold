use cargohold::{Collection, CollectionAdmin};

use crate::apps::fields_relationship::base_fields;

pub fn relationship_filter_true() -> Collection {
    Collection::new("relation-filter-true")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .field(base_fields::name())
        .versions(false)
}
