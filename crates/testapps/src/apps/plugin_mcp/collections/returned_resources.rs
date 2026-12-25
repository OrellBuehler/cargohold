use cargohold::{Collection, FieldAdmin, relationship, text, textarea};

pub fn returned_resources() -> Collection {
    Collection::new("returned-resources")
        .field(
            text("uri")
                .admin(FieldAdmin::new().description("The URI of the resource"))
                .required(),
        )
        .field(
            textarea("content")
                .admin(FieldAdmin::new().description("The content of the resource"))
                .required(),
        )
        .field(
            relationship("user", "users")
                .admin(FieldAdmin::new().description("The user sent the prompt to modify"))
                .required(),
        )
        .versions(false)
}
