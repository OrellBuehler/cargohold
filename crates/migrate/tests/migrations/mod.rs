use cargohold::db::Migration;

#[path = "20251225_120000_first.rs"]
mod m20251225_120000_first;

#[rustfmt::skip]
pub fn all() -> Vec<Migration> {
    vec![
        Migration::new(
            "20251225_120000_first",
            m20251225_120000_first::up,
            m20251225_120000_first::down,
        ),
    ]
}
