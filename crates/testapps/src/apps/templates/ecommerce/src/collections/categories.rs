use cargohold::{Collection, CollectionAdmin, slug, text};

use crate::apps::templates::ecommerce::src::access::admin_only;

pub fn categories() -> Collection {
    Collection::new("categories")
        .create_access(admin_only::admin_only)
        .delete_access(admin_only::admin_only)
        .read_access(|_| true)
        .update_access(admin_only::admin_only)
        .admin(
            CollectionAdmin::new()
                .use_as_title("title")
                .group("Content"),
        )
        .field(text("title").required())
        .field(slug("slug").use_as_slug("title"))
}
