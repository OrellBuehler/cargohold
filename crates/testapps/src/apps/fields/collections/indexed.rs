use cargohold::{Collection, array, collapsible, group, point, relationship, text};

pub fn indexed_fields() -> Collection {
    Collection::new("indexed-fields")
        .field(text("text").index().required())
        .field(text("uniqueText").unique())
        .field(relationship("uniqueRelationship", "text-fields").unique())
        .field(
            relationship("uniqueHasManyRelationship", "text-fields")
                .unique()
                .has_many(true),
        )
        .field(
            relationship("uniqueHasManyRelationship_2", "text-fields")
                .has_many(true)
                .unique(),
        )
        .field(relationship("uniquePolymorphicRelationship", ["text-fields"]).unique())
        .field(relationship("uniquePolymorphicRelationship_2", ["text-fields"]).unique())
        .field(
            relationship("uniqueHasManyPolymorphicRelationship", ["text-fields"])
                .unique()
                .has_many(true),
        )
        .field(
            relationship("uniqueHasManyPolymorphicRelationship_2", ["text-fields"])
                .unique()
                .has_many(true),
        )
        .field(
            text("uniqueRequiredText")
                .default_value("uniqueRequired")
                .required()
                .unique(),
        )
        .field(
            text("localizedUniqueRequiredText")
                .default_value("localizedUniqueRequired")
                .localized()
                .required()
                .unique(),
        )
        .field(point("point"))
        .field(
            group("group")
                .field(text("localizedUnique").localized().unique())
                .field(text("unique").unique())
                .field(point("point")),
        )
        .field(
            collapsible("Collapsible")
                .field(text("collapsibleLocalizedUnique").localized().unique())
                .field(
                    text("collapsibleTextUnique")
                        .label("collapsibleTextUnique")
                        .unique(),
                ),
        )
        .field(text("someText").index())
        .field(array("some").index().field(text("text").index()))
}
