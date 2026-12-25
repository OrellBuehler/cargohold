use cargohold::{Collection, json};

pub fn no_groupable_collection() -> Collection {
    Collection::new("no-groupable")
        .authorship(false)
        .timestamps(false)
        .versions(false)
        .field(json("json"))
}
