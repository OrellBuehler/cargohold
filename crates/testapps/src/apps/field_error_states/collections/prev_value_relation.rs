use cargohold::{Collection, relationship};

pub fn prev_value_relation() -> Collection {
    Collection::new("prev-value-relation")
        .field(relationship("previousValueRelation", "prev-value"))
        .versions(false)
}
