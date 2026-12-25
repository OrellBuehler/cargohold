use cargohold::{Global, GlobalAdmin, text};

pub fn global_group1_b() -> Global {
    Global::new("group-globals-two")
        .admin(GlobalAdmin::new().group("Group"))
        .field(text("title"))
        .versions(false)
}
