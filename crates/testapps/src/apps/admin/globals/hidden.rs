use cargohold::{Global, GlobalAdmin, Hidden, SyncFunction, text};

pub fn global_hidden() -> Global {
    Global::new("hidden-global")
        .admin(GlobalAdmin::new().hidden(Hidden::Function(SyncFunction::new(|_| true))))
        .field(text("title"))
        .versions(false)
}
