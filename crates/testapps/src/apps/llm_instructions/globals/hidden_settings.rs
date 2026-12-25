use cargohold::{Global, GlobalAdmin};

pub fn hidden_settings() -> Global {
    Global::new("hidden-settings")
        .admin(GlobalAdmin::new().hidden(true))
        .llm_instructions("Preserve hidden settings.")
}
