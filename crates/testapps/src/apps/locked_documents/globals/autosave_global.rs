use cargohold::{Autosave, Drafts, Global, GlobalVersions, text};

pub fn autosave_global() -> Global {
    Global::new("autosave-global")
        .field(text("text"))
        .versions(
            GlobalVersions::new().drafts(Drafts::new().autosave(Autosave {
                interval: Some(100),
                ..Autosave::default()
            })),
        )
}
