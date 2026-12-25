use cargohold::{Collection, CollectionAdmin, group, text};

use crate::apps::fields_relationship::base_fields;

pub fn relation_with_title() -> Collection {
    Collection::new("relation-with-title")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .fields(
            [
                base_fields::base_relationship_fields(),
                vec![
                    group("meta")
                        .field(text("title").label("Meta Title"))
                        .into(),
                ],
            ]
            .concat(),
        )
        .versions(false)
}
