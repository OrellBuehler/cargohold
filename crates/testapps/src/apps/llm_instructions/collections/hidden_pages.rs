use cargohold::{Collection, CollectionAdmin};

pub fn hidden_pages() -> Collection {
    Collection::new("hidden-pages")
        .admin(CollectionAdmin::new().hidden(true))
        .llm_instructions("Keep hidden pages private.")
}
