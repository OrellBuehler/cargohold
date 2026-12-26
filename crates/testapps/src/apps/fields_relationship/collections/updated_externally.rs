use cargohold::{
    Collection, Component, FieldAdmin, FieldComponents, document, relationship, row, ui,
};

pub fn relationship_updated_externally() -> Collection {
    Collection::new("relation-updated-externally")
        .field(
            row()
                .field(
                    relationship("relationPrePopulate", "collection-1")
                        .admin(FieldAdmin::new().width("75%")),
                )
                .field(
                    ui("prePopulate").admin(
                        FieldAdmin::new()
                            .components(FieldComponents {
                                field: Some(Component::with_props(
                                    "/PopulateFieldButton/index.js#PopulateFieldButton",
                                    document! {
                                        "hasMany": false,
                                        "hasMultipleRelations": false,
                                        "targetFieldPath": "relationPrePopulate",
                                    },
                                )),
                                ..FieldComponents::default()
                            })
                            .width("25%"),
                    ),
                ),
        )
        .field(
            row()
                .field(
                    relationship("relationHasMany", "collection-1")
                        .admin(FieldAdmin::new().width("75%"))
                        .has_many(true),
                )
                .field(
                    ui("prePopulateRelationHasMany").admin(
                        FieldAdmin::new()
                            .components(FieldComponents {
                                field: Some(Component::with_props(
                                    "/PopulateFieldButton/index.js#PopulateFieldButton",
                                    document! {
                                        "hasMultipleRelations": false,
                                        "targetFieldPath": "relationHasMany",
                                    },
                                )),
                                ..FieldComponents::default()
                            })
                            .width("25%"),
                    ),
                ),
        )
        .field(
            row()
                .field(
                    relationship("relationToManyHasMany", ["collection-1", "collection-2"])
                        .admin(FieldAdmin::new().width("75%"))
                        .has_many(true),
                )
                .field(
                    ui("prePopulateToMany").admin(
                        FieldAdmin::new()
                            .components(FieldComponents {
                                field: Some(Component::with_props(
                                    "/PopulateFieldButton/index.js#PopulateFieldButton",
                                    document! {
                                        "hasMultipleRelations": true,
                                        "targetFieldPath": "relationToManyHasMany",
                                    },
                                )),
                                ..FieldComponents::default()
                            })
                            .width("25%"),
                    ),
                ),
        )
        .versions(false)
}
