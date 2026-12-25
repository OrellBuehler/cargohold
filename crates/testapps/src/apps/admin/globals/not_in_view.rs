use cargohold::{Global, GlobalAdmin, Label, text};

pub fn global_not_in_view() -> Global {
    Global::new("not-in-view-global")
        .admin(GlobalAdmin::new().group(Label::Hidden))
        .field(text("title"))
        .versions(false)
}
