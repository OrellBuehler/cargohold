use cargohold::{Auth, Collection, checkbox};

pub fn admins() -> Collection {
    Collection::new("admin-users")
        .auth(Auth::new().use_api_key(true))
        .field(checkbox("canManageAPIKeys").default_value(false))
        .field(checkbox("canUpdateAPIKeys").default_value(false))
}
