use cargohold::db::Migration;

#[path = "20261216_183112_initial.rs"]
mod m20261216_183112_initial;

#[rustfmt::skip]
pub fn all() -> Vec<Migration> {
    vec![
        Migration::new("20261216_183112_initial", m20261216_183112_initial::up, m20261216_183112_initial::down),
    ]
}
