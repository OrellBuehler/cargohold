use cargohold::{Collection, CollectionAdmin, text};

use crate::apps::templates::website::src::access::authenticated;

pub fn users() -> Collection {
    Collection::new("users")
        .admin_access(authenticated::users_admin_access)
        .create_access(authenticated::authenticated)
        .delete_access(authenticated::authenticated)
        .read_access(authenticated::authenticated)
        .update_access(authenticated::authenticated)
        .admin(
            CollectionAdmin::new()
                .default_columns(["name", "email"])
                .use_as_title("name"),
        )
        .auth(true)
        .field(text("name"))
        .timestamps(true)
        .versions(false)
}
