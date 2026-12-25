use cargohold::{Collection, point, text};

pub fn points() -> Collection {
    Collection::new("points")
        .field(text("text"))
        .field(point("point"))
        .versions(false)
}
