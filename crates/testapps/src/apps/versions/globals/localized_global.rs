use cargohold::{Global, GlobalVersions, text};

pub fn localized_global() -> Global {
    Global::new("localized-global")
        .field(text("title").localized())
        .field(text("content").localized())
        .versions(GlobalVersions::new().drafts(true))
}
