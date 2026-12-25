use cargohold::{Global, GlobalVersions, text};

pub fn max_versions() -> Global {
    Global::new("max-versions")
        .field(text("title"))
        .versions(GlobalVersions::new().max(2).drafts(true))
}
