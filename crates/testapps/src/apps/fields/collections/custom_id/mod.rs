pub mod custom_row_id;
pub mod custom_tab_id;

use cargohold::{Collection, CollectionAdmin, Labels, text};

pub fn custom_id() -> Collection {
    Collection::new("custom-id")
        .admin(CollectionAdmin::new().use_as_title("id"))
        .field(text("id"))
        .labels(Labels::new("Custom ID", "Custom IDs"))
}
