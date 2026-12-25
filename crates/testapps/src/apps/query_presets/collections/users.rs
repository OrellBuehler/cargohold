use cargohold::{Collection, CollectionAdmin, text};

use crate::apps::query_presets::fields::roles;

pub fn users() -> Collection {
    Collection::new("users")
        .admin(CollectionAdmin::new().use_as_title("name"))
        .auth(true)
        .field(text("name"))
        .field(roles::roles())
        .versions(false)
}
