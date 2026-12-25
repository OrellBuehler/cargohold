use cargohold::{Field, checkbox};

pub fn invert_background() -> Field {
    checkbox("invertBackground").into()
}
