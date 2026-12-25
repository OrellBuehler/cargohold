use cargohold::{Collection, CollectionAdmin, field, text};

pub fn base_list_filter() -> Collection {
    Collection::new("base-list-filters")
        .admin(
            CollectionAdmin::new()
                .base_list_filter(|_| Some(field("title").not_equals("hide me")))
                .use_as_title("title"),
        )
        .field(text("title"))
        .versions(false)
}
