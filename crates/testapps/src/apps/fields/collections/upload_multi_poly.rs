use cargohold::{Collection, text, upload};

pub fn uploads() -> Collection {
    Collection::new("uploads-multi-poly")
        .field(text("text"))
        .field(upload("media", ["uploads", "uploads2"]).has_many(true))
        .versions(false)
}
