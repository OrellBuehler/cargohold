use cargohold::{
    Collection, CollectionAdmin, FieldAdmin, FieldComponents, Label, array, group, json,
    relationship, row, select, tab, tabs, text, unnamed_group,
};

pub fn group_fields() -> Collection {
    Collection::new("group-fields")
        .admin(CollectionAdmin::new().default_columns([
            "id",
            "group",
            "insideUnnamedGroup",
            "deeplyNestedGroup",
        ]))
        .field(
            group("group")
                .label("Group Field")
                .default_value(json!({ "defaultParent": "set from parent" }))
                .admin(FieldAdmin::new().description("This is a group."))
                .field(text("text").required().default_value("set from parent"))
                .field(text("defaultParent").default_value("child takes priority"))
                .field(text("defaultChild").default_value("child takes priority"))
                .field(
                    group("subGroup")
                        .field(text("textWithinGroup"))
                        .field(array("arrayWithinGroup").field(text("textWithinArray"))),
                ),
        )
        .field(
            array("arrayOfGroups")
                .default_value(json!([{ "groupItem": { "text": "Hello world" } }]))
                .field(group("groupItem").field(text("text"))),
        )
        .field(group("localizedGroup").field(text("text")).localized())
        .field(group("potentiallyEmptyGroup").field(text("text")))
        .field(
            row()
                .field(
                    group("groupInRow")
                        .field(text("field"))
                        .field(text("secondField"))
                        .field(text("thirdField")),
                )
                .field(
                    group("secondGroupInRow")
                        .field(text("field"))
                        .field(group("nestedGroup").field(text("nestedField"))),
                ),
        )
        .field(
            tabs().tab(
                tab("groups").label("Groups in tabs").field(
                    row()
                        .field(
                            group("groupInRow")
                                .field(text("field"))
                                .field(text("secondField"))
                                .field(text("thirdField")),
                        )
                        .field(
                            group("secondGroupInRow")
                                .field(text("field"))
                                .field(group("nestedGroup").field(text("nestedField"))),
                        ),
                ),
            ),
        )
        .field(
            group("camelCaseGroup").field(
                array("array")
                    .field(text("text").localized())
                    .field(array("array").field(text("text"))),
            ),
        )
        .field(
            group("localizedGroupArr")
                .localized()
                .field(array("array").field(text("text"))),
        )
        .field(
            group("localizedGroupSelect")
                .localized()
                .field(select("select", ["one", "two"]).has_many(true)),
        )
        .field(
            group("localizedGroupRel")
                .localized()
                .field(relationship("email", "email-fields")),
        )
        .field(
            group("localizedGroupManyRel")
                .localized()
                .field(relationship("email", "email-fields").has_many(true)),
        )
        .field(
            group("localizedGroupPolyRel")
                .localized()
                .field(relationship("email", ["email-fields"])),
        )
        .field(
            group("localizedGroupPolyHasManyRel")
                .localized()
                .field(relationship("email", ["email-fields"]).has_many(true)),
        )
        .field(
            unnamed_group()
                .label("Unnamed group")
                .field(text("insideUnnamedGroup")),
        )
        .field(unnamed_group().field(text("insideGroupWithNoLabel")))
        .field(
            unnamed_group().label("Deeply nested group").field(
                unnamed_group().label("Deeply nested group").field(
                    group("deeplyNestedGroup")
                        .label("Deeply nested group")
                        .field(
                            unnamed_group().label("Deeply nested group").field(
                                unnamed_group()
                                    .label("Deeply nested group")
                                    .field(text("insideNestedUnnamedGroup")),
                            ),
                        ),
                ),
            ),
        )
        .field(
            group("groupWithStaticDescription")
                .admin(FieldAdmin::new().description("Static group description"))
                .field(text("text"))
                .without_label(),
        )
        .field(
            group("groupWithFunctionDescription")
                .admin(
                    FieldAdmin::new()
                        .description(Label::new(|_| "Function group description".to_string())),
                )
                .field(text("text"))
                .without_label(),
        )
        .field(
            group("groupWithEmptyDescription")
                .admin(FieldAdmin::new().components(FieldComponents {
                    description: Some(
                        "./collections/Group/EmptyDescription.tsx#EmptyDescription".into(),
                    ),
                    ..FieldComponents::default()
                }))
                .field(text("text"))
                .without_label(),
        )
}
