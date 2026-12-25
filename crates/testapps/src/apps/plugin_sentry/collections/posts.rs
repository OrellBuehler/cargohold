use cargohold::{Collection, text};

pub fn posts() -> Collection {
    Collection::new("posts")
        .create_access(|_| false)
        .read_access(|_| true)
        .field(text("text"))
        .versions(false)
}
