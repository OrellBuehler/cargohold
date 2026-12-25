use cargohold::{Collection, text};

use crate::apps::field_access_context::shared;

pub fn children() -> Collection {
    Collection::new("field-access-context-children")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .field(text("title"))
        .field(text("childReadProbe").read_access(shared::access_create_probe_create_access))
}
