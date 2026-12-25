use cargohold::{Field, select};

pub fn roles() -> Field {
    select(
        "roles",
        [("admin", "Admin"), ("editor", "Editor"), ("user", "User")],
    )
    .has_many(true)
    .into()
}
