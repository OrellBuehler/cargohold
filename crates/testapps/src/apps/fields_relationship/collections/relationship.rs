use cargohold::{
    Access, Collection, CollectionAdmin, Error, FieldAdmin, FilterOptions, FilterOptionsArgs,
    Result, array, collapsible, field, relationship, text,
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

// Not ported yet: fields-relationship/collections/Relationship/index.ts:72
//
// (args: FilterOptionsProps<FieldsRelationship>) => {
//   return {
//     id: {
//       equals: args.data.relationship,
//     },
//   }
// }
fn relationship_filtered_by_id_filter_options(_: FilterOptionsArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "fields-relationship/collections/Relationship/index.ts:72",
    ))
}

// Not ported yet: fields-relationship/collections/Relationship/index.ts:149
//
// (args: FilterOptionsProps<FieldsRelationship>) => {
//   return {
//     id: {
//       equals: args.data.relationship,
//     },
//   }
// }
fn relationship_filtered_async_filter_options(_: FilterOptionsArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "fields-relationship/collections/Relationship/index.ts:149",
    ))
}

// Not ported yet: fields-relationship/collections/Relationship/index.ts:161
//
// ({ relationTo, siblingData }) => {
//   if (relationTo === relationOneSlug) {
//     return { name: { equals: 'include' } }
//   }
//
//   if (relationTo === relationTrueFilterOptionSlug) {
//     return true
//   }
//
//   if (relationTo === relationFalseFilterOptionSlug) {
//     return false
//   }
//
//   if (siblingData.filter) {
//     return { name: { contains: siblingData.filter } }
//   }
//
//   return { and: [] }
// }
fn relationship_many_filtered_filter_options(_: FilterOptionsArgs) -> Result<Access> {
    Err(Error::not_implemented(
        "fields-relationship/collections/Relationship/index.ts:161",
    ))
}
