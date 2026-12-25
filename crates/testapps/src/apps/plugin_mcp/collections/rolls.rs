use cargohold::{Collection, FieldAdmin, number, relationship};

pub fn rolls() -> Collection {
    Collection::new("rolls")
        .field(
            number("sides")
                .admin(
                    FieldAdmin::new().description("The number of sides on the die that was rolled"),
                )
                .required(),
        )
        .field(
            number("result")
                .admin(FieldAdmin::new().description("The result of the die roll"))
                .required(),
        )
        .field(
            relationship("user", "users")
                .admin(FieldAdmin::new().description("The user who rolled the die"))
                .required(),
        )
        .versions(false)
}
