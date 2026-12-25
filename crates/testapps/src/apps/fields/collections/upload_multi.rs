use cargohold::{Collection, text, upload};

pub fn uploads() -> Collection {
    Collection::new("uploads-multi")
        .field(text("text"))
        .field(upload("media", "uploads").has_many(true))
        .versions(false)
}
