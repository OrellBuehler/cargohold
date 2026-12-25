use cargohold::{Global, GlobalAdmin, text};

pub fn global_group1_a() -> Global {
    Global::new("group-globals-one")
        .admin(GlobalAdmin::new().group("Group"))
        .field(text("title"))
        .label("Group Globals 1")
        .versions(false)
}
