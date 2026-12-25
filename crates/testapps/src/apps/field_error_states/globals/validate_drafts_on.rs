use cargohold::{Drafts, Global, GlobalVersions, group, text};

pub fn global_validate_drafts_on() -> Global {
    Global::new("global-validate-drafts-on")
        .field(group("group").field(text("title").required()))
        .versions(GlobalVersions::new().drafts(Drafts::new().autosave(true).validate(true)))
}
