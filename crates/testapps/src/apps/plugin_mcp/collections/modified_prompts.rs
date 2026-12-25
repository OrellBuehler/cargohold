use cargohold::{Collection, FieldAdmin, relationship, textarea};

pub fn modified_prompts() -> Collection {
    Collection::new("modified-prompts")
        .field(
            textarea("original")
                .admin(FieldAdmin::new().description("The original prompt"))
                .required(),
        )
        .field(
            textarea("modified")
                .admin(FieldAdmin::new().description("The modified prompt"))
                .required(),
        )
        .field(
            relationship("user", "users")
                .admin(FieldAdmin::new().description("The user sent the prompt to modify"))
                .required(),
        )
        .versions(false)
}
