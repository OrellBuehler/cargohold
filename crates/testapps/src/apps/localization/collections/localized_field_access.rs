use cargohold::{Collection, Error, FieldAccessArgs, Result, text};

pub fn localized_field_access() -> Collection {
    Collection::new("localized-field-access")
        .create_access(|_| true)
        .read_access(|_| true)
        .field(text("title").localized())
        .field(text("notes").read_access(notes_read_access).localized())
}

// Not ported yet: localization/collections/LocalizedFieldAccess/index.ts:21
//
// ({ req: { user } }) => Boolean(user)
fn notes_read_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented(
        "localization/collections/LocalizedFieldAccess/index.ts:21",
    ))
}
