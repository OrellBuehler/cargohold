use cargohold::{Global, text};

pub fn menu_global() -> Global {
    Global::new("menu")
        .field(text("globalText"))
        .versions(false)
}
