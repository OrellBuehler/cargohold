use cargohold::{
    Access, Collection, CollectionAdmin, FieldAdmin, FilterOptions, FilterOptionsArgs, Value,
    Where, array, collapsible, field, relationship, text,
};

pub fn fields_relationship() -> Collection {
    Collection::new("fields-relationship")
        .admin(CollectionAdmin::new().default_columns([
            "id",
            "relationship",
            "relationshipRestricted",
            "relationshipHasManyMultiple",
            "relationshipWithTitle",
        ]))
        .field(relationship("relationToSelf", "fields-relationship"))
        .field(relationship("relationship", "relation-one"))
        .field(relationship("relationshipHasMany", "relation-one").has_many(true))
        .field(relationship(
            "relationshipMultiple",
            ["relation-one", "relation-two"],
        ))
        .field(
            relationship(
                "relationshipHasManyMultiple",
                ["relation-one", "relation-two"],
            )
            .has_many(true),
        )
        .field(relationship(
            "relationshipRestricted",
            "relation-restricted",
        ))
        .field(
            relationship("relationshipRestrictedFiltered", "relation-restricted")
                .filter_options(FilterOptions::function(|_| true)),
        )
        .field(relationship("relationshipWithTitle", "relation-with-title"))
        .field(
            relationship("relationshipFilteredByID", "relation-one")
                .label("Relationship Filtered By ID")
                .filter_options(FilterOptions::function(
                    relationship_filtered_by_id_filter_options,
                ))
                .admin(FieldAdmin::new().description(
                    "This will filter the relationship options based on id, which \
        is the same as the relationship field in this document",
                )),
        )
        .field(
            relationship("relationshipFilteredByField", "fields-relationship")
                .filter_options(FilterOptions::function(|_| {
                    field("filter").equals("Include me")
                }))
                .admin(FieldAdmin::new().description(
                    "This will filter the relationship options if the filter field \
        in this document is set to \"Include me\"",
                )),
        )
        .field(
            collapsible("Collapsible").field(
                relationship("filteredByFieldInCollapsible", "fields-relationship")
                    .filter_options(FilterOptions::function(|_| {
                        field("filter").equals("Include me")
                    }))
                    .admin(FieldAdmin::new().description(
                        "This will filter the relationship options if the filter field \
        in this document is set to \"Include me\"",
                    )),
            ),
        )
        .field(
            array("array").label("Array").field(
                relationship("filteredByFieldInArray", "fields-relationship")
                    .filter_options(FilterOptions::function(|_| {
                        field("filter").equals("Include me")
                    }))
                    .admin(FieldAdmin::new().description(
                        "This will filter the relationship options if the filter field \
        in this document is set to \"Include me\"",
                    )),
            ),
        )
        .field(
            relationship("relationshipFilteredAsync", "relation-one").filter_options(
                FilterOptions::function(relationship_filtered_async_filter_options),
            ),
        )
        .field(
            relationship(
                "relationshipManyFiltered",
                [
                    "relation-with-title",
                    "relation-filter-false",
                    "relation-filter-true",
                    "relation-one",
                ],
            )
            .filter_options(FilterOptions::function(
                relationship_many_filtered_filter_options,
            ))
            .has_many(true),
        )
        .field(text("filter"))
        .field(
            relationship("relationshipReadOnly", "relation-one")
                .admin(FieldAdmin::new().read_only(true)),
        )
        .versions(false)
}

fn relationship_filtered_by_id_filter_options(args: FilterOptionsArgs) -> Where {
    field("id").equals(args.data.get("relationship").cloned().unwrap_or_default())
}

fn relationship_filtered_async_filter_options(args: FilterOptionsArgs) -> Where {
    field("id").equals(args.data.get("relationship").cloned().unwrap_or_default())
}

fn relationship_many_filtered_filter_options(args: FilterOptionsArgs) -> Access {
    match args.relation_to.as_deref() {
        Some("relation-one") => return field("name").equals("include").into(),
        Some("relation-filter-true") => return Access::Allow,
        Some("relation-filter-false") => return Access::Deny,
        _ => {}
    }
    match args.sibling_data.get("filter").and_then(Value::as_str) {
        Some(filter) if !filter.is_empty() => field("name").contains(filter).into(),
        _ => Where::default().into(),
    }
}
