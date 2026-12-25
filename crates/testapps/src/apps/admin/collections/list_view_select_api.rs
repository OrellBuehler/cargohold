use cargohold::{Collection, CollectionAdmin, document, group, text};

pub fn list_view_select_api() -> Collection {
    Collection::new("list-view-select-api")
        .admin(CollectionAdmin::new().components(document! {
            "beforeListTable": [
                "./collections/ListViewSelectAPI/BeforeListTable/index.tsx#BeforeListTable",
            ],
        }))
        .field(text("title"))
        .field(text("description"))
        .field(group("group").field(text("groupNameField")))
        .versions(false)
}
