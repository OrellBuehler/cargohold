use cargohold::{
    Collection, CollectionAdmin, CollectionVersions, Drafts, FieldAdmin, FieldComponents, Labels,
    text,
};

use crate::apps::plugin_nested_docs::collections::populate_full_title;

pub fn pages() -> Collection {
    Collection::new("pages")
        .labels(Labels::new("Page", "Pages"))
        .admin(CollectionAdmin::new().use_as_title("fullTitle"))
        .versions(CollectionVersions::new().drafts(Drafts::new().schedule_publish(true)))
        .read_access(|_| true)
        .field(text("title").label("Title").required())
        .field(text("slug").label("Slug").required())
        .field(
            text("fullTitle")
                .localized()
                .before_change(populate_full_title::populate_full_title)
                .admin(FieldAdmin::new().components(FieldComponents::default())),
        )
}
