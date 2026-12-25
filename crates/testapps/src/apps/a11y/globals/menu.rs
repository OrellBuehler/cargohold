use cargohold::{Global, text};

pub fn menu_global() -> Global {
    Global::new("menu")
        .frontend_url(|_| "https://example.com/accessibility-post")
        .field(text("globalText"))
        .versions(true)
}
