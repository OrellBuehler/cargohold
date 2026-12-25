use cargohold::{Global, text};

pub fn versions_disabled_global() -> Global {
    Global::new("versions-disabled-global")
        .read_versions_access(|_| true)
        .field(text("title"))
        .versions(false)
}
