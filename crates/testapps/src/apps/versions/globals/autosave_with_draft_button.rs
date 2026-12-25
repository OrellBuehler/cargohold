use cargohold::{Autosave, Drafts, Global, GlobalVersions, text};

pub fn autosave_with_draft_button_global() -> Global {
    Global::new("autosave-with-draft-button-global")
        .field(text("title").localized().required())
        .label("Autosave with Draft Button Global")
        .versions(
            GlobalVersions::new().drafts(Drafts::new().autosave(Autosave {
                show_save_draft_button: true,
                interval: Some(1000),
            })),
        )
}
