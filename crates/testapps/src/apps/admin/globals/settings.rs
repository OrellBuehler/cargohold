use cargohold::{Global, checkbox};

pub fn settings() -> Global {
    Global::new("settings")
        .field(checkbox("canAccessProtected"))
        .versions(false)
}
