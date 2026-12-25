use cargohold::{Collection, text, upload};

pub fn uploads() -> Collection {
    Collection::new("uploads-poly")
        .field(text("text"))
        .field(upload("media", ["uploads", "uploads2"]))
        .versions(false)
}
