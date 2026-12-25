use cargohold::{Global, GlobalVersions, text};

pub fn menu_global() -> Global {
    Global::new("menu")
        .versions(GlobalVersions::new().drafts(false))
        .field(text("globalText"))
}
