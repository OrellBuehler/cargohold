use cargohold::db::Migration;

#[path = "20261226_042632_initial.rs"]
mod m20261226_042632_initial;

#[rustfmt::skip]
pub fn all() -> Vec<Migration> {
    vec![
        Migration::new("20261226_042632_initial", m20261226_042632_initial::up, m20261226_042632_initial::down),
    ]
}
