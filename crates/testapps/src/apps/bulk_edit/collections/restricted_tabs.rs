use cargohold::{Collection, CollectionAdmin, tab, tabs, text};

pub fn restricted_tabs_collection() -> Collection {
    Collection::new("restricted-tabs")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .authorship(false)
        .field(text("title"))
        .field(text("noUpdate").update_access(|_| false))
        .field(
            tabs().tab(
                tab("namedTab")
                    .field(text("namedTabText").label("Named Tab Field"))
                    .field(
                        text("namedTabNoUpdate")
                            .label("Named Tab No Update")
                            .update_access(|_| false),
                    ),
            ),
        )
        .versions(false)
}
