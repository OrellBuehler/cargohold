use cargohold::{BaseFilterArgs, Collection, CollectionAdmin, Error, Result, Where, text};

pub fn base_list_filter() -> Collection {
    Collection::new("base-list-filters")
        .admin(
            CollectionAdmin::new()
                .base_list_filter(base_list_filters_base_list_filter)
                .use_as_title("title"),
        )
        .field(text("title"))
        .versions(false)
}

// Not ported yet: admin/collections/BaseListFilter.ts:6
//
// () => ({
//   title: {
//     not_equals: 'hide me',
//   },
// })
fn base_list_filters_base_list_filter(_: BaseFilterArgs) -> Result<Option<Where>> {
    Err(Error::not_implemented(
        "admin/collections/BaseListFilter.ts:6",
    ))
}
