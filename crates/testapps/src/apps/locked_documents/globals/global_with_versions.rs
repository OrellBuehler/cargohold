use cargohold::{Global, GlobalVersions, text};

pub fn global_with_versions() -> Global {
    Global::new("global-with-versions")
        .field(text("text"))
        .versions(GlobalVersions::new().drafts(true))
}
