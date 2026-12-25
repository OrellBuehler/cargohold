use cargohold::{Drafts, Global, GlobalVersions, text};

pub fn autosave_without_localization() -> Global {
    Global::new("autosave-without-localization-global")
        .field(text("title").required())
        .versions(GlobalVersions::new().drafts(Drafts::new().autosave(true)))
}
