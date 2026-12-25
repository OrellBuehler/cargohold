use cargohold::{
    Access, Collection, DefaultValue, DefaultValueArgs, DocumentExt, FieldAdmin, FilterOptions,
    FilterOptionsArgs, Value, array, field, json, relationship, text,
};

pub fn relationship_fields() -> Collection {
    Collection::new("relationship-fields")
        .field(text("text"))
        .field(
            relationship("relationship", ["text-fields", "array-fields"])
                .required()
                .admin(
                    FieldAdmin::new()
                        .sort_options(json!({ "text-fields": "-id", "array-fields": "-id" })),
                ),
        )
        .field(
            relationship(
                "relationHasManyPolymorphic",
                ["text-fields", "array-fields"],
            )
            .has_many(true)
            .admin(FieldAdmin::new().sort_options(json!({ "text-fields": "-text" }))),
        )
        .field(relationship("relationToSelf", "relationship-fields"))
        .field(relationship(
            "relationToSelfSelectOnly",
            "relationship-fields",
        ))
        .field(
            relationship("relationWithAllowCreateToFalse", "users")
                .admin(FieldAdmin::new().allow_create(false))
                .default_value(DefaultValue::function(
                    relation_with_allow_create_to_false_default_value,
                )),
        )
        .field(
            relationship("relationWithAllowEditToFalse", "users")
                .admin(FieldAdmin::new().allow_edit(false))
                .default_value(DefaultValue::function(
                    relation_with_allow_edit_to_false_default_value,
                )),
        )
        .field(
            relationship("relationWithDynamicDefault", "users").default_value(
                DefaultValue::function(relation_with_dynamic_default_default_value),
            ),
        )
        .field(
            relationship("relationHasManyWithDynamicDefault", ["users"]).default_value(
                DefaultValue::function(relation_has_many_with_dynamic_default_default_value),
            ),
        )
        .field(
            relationship("relationshipWithMin", "text-fields")
                .has_many(true)
                .min_rows(2),
        )
        .field(
            relationship("relationshipWithMax", "text-fields")
                .has_many(true)
                .max_rows(2),
        )
        .field(relationship("relationshipHasMany", "text-fields").has_many(true))
        .field(array("array").field(relationship("relationship", "text-fields")))
        .field(
            relationship("relationshipWithMinRows", ["text-fields"])
                .has_many(true)
                .min_rows(2),
        )
        .field(relationship("relationToRow", "row-fields"))
        .field(relationship("relationToRowMany", "row-fields").has_many(true))
        .field(
            relationship("relationshipDrawer", "text-fields")
                .admin(FieldAdmin::new().appearance("drawer")),
        )
        .field(
            relationship("relationshipDrawerReadOnly", "text-fields")
                .admin(FieldAdmin::new().read_only(true).appearance("drawer")),
        )
        .field(
            relationship(
                "polymorphicRelationshipDrawer",
                ["text-fields", "array-fields"],
            )
            .admin(FieldAdmin::new().appearance("drawer")),
        )
        .field(
            relationship("relationshipDrawerHasMany", "text-fields")
                .admin(FieldAdmin::new().appearance("drawer"))
                .has_many(true),
        )
        .field(
            relationship(
                "relationshipDrawerHasManyPolymorphic",
                ["text-fields", "array-fields"],
            )
            .admin(FieldAdmin::new().appearance("drawer"))
            .has_many(true),
        )
        .field(
            relationship("relationshipDrawerWithAllowCreateFalse", "text-fields")
                .admin(FieldAdmin::new().allow_create(false).appearance("drawer")),
        )
        .field(
            relationship("relationshipDrawerWithFilterOptions", ["text-fields"])
                .admin(FieldAdmin::new().appearance("drawer"))
                .filter_options(FilterOptions::function(
                    relationship_drawer_with_filter_options_filter_options,
                )),
        )
        .field(relationship("relationToCollapsible", "collapsible-fields"))
        .field(relationship("relationToGroup", "group-fields"))
        .versions(false)
}

fn relation_with_allow_create_to_false_default_value(args: DefaultValueArgs) -> Value {
    args.req
        .user
        .as_ref()
        .map_or(Value::Null, |user| user.id().into())
}

fn relation_with_allow_edit_to_false_default_value(args: DefaultValueArgs) -> Value {
    args.req
        .user
        .as_ref()
        .map_or(Value::Null, |user| user.id().into())
}

fn relation_with_dynamic_default_default_value(args: DefaultValueArgs) -> Value {
    args.req
        .user
        .as_ref()
        .map_or(Value::Null, |user| user.id().into())
}

fn relation_has_many_with_dynamic_default_default_value(args: DefaultValueArgs) -> Value {
    args.req.user.as_ref().map_or(
        Value::Null,
        |user| json!({ "relationTo": "users", "value": user.id() }),
    )
}

fn relationship_drawer_with_filter_options_filter_options(args: FilterOptionsArgs) -> Access {
    match args.relation_to.as_deref() {
        Some("text-fields") => field("text").equals("list drawer test").into(),
        _ => Access::Allow,
    }
}
