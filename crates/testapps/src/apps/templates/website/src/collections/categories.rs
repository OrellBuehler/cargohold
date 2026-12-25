use cargohold::{Collection, CollectionAdmin, slug, text};

use crate::apps::templates::website::src::access::authenticated;

pub fn categories() -> Collection {
    Collection::new("categories")
        .create_access(authenticated::authenticated)
        .delete_access(authenticated::authenticated)
        .read_access(|_| true)
        .update_access(authenticated::authenticated)
        .admin(CollectionAdmin::new().use_as_title("title"))
        .field(text("title").required())
        .field(slug("slug").use_as_slug("title"))
}
