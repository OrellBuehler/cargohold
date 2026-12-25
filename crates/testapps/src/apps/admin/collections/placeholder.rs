use cargohold::{Collection, FieldAdmin, relationship, select};

pub fn placeholder() -> Collection {
    Collection::new("placeholder")
        .field(select("defaultSelect", [("option1", "Option 1")]))
        .field(
            select("placeholderSelect", [("option1", "Option 1")])
                .admin(FieldAdmin::new().placeholder("Custom placeholder")),
        )
        .field(relationship("defaultRelationship", "posts"))
        .field(
            relationship("placeholderRelationship", "posts")
                .admin(FieldAdmin::new().placeholder("Custom placeholder")),
        )
}
