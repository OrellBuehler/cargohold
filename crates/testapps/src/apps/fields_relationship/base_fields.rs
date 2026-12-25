use cargohold::{Field, text};

pub fn base_relationship_fields() -> Vec<Field> {
    vec![name()]
}

pub fn name() -> Field {
    text("name").into()
}
