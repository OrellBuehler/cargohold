use cargohold::{Collection, FieldAdmin, text, upload};

pub fn uploads() -> Collection {
    Collection::new("uploads-restricted")
        .field(text("text"))
        .field(upload("uploadWithoutRestriction", "uploads"))
        .field(
            upload("uploadWithAllowCreateFalse", "uploads")
                .admin(FieldAdmin::new().allow_create(false)),
        )
        .field(
            upload("uploadMultipleWithAllowCreateFalse", "uploads")
                .has_many(true)
                .admin(FieldAdmin::new().allow_create(false)),
        )
        .versions(false)
}
