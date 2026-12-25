use cargohold::{Collection, join, relationship};

pub fn self_joins() -> Collection {
    Collection::new("self-joins")
        .field(relationship("rel", "self-joins"))
        .field(join("joins", "self-joins", "rel"))
        .versions(false)
}
