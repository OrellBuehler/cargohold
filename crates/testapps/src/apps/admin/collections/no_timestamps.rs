use cargohold::{Collection, text};

pub fn no_timestamps_collection() -> Collection {
    Collection::new("no-timestamps")
        .timestamps(false)
        .field(text("title"))
        .versions(false)
}
