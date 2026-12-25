use cargohold::{Collection, CollectionAdmin, Upload, rich_text, text};

use crate::apps::templates::ecommerce::src::access::admin_only;

// Not ported yet: caption: editor (lexicalEditor), src/collections/Media.ts:36
pub fn media() -> Collection {
    Collection::new("media")
        .admin(CollectionAdmin::new().group("Content"))
        .create_access(admin_only::admin_only)
        .delete_access(admin_only::admin_only)
        .read_access(|_| true)
        .update_access(admin_only::admin_only)
        .field(text("alt").required())
        .field(rich_text("caption"))
        .upload(Upload::new().static_dir("../public/media"))
}
