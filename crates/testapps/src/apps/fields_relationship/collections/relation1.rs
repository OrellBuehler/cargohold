use cargohold::{Collection, Label, Labels};

use crate::apps::fields_relationship::base_fields;

pub fn relation1() -> Collection {
    Collection::new("relation-one")
        .field(base_fields::name())
        .labels(Labels::new(
            Label::languages([("en", "Relation One")]),
            Label::languages([("en", "Relation Ones")]),
        ))
        .versions(false)
}
