use cargohold::{Collection, FieldAccessArgs, text};

pub fn localized_field_access() -> Collection {
    Collection::new("localized-field-access")
        .create_access(|_| true)
        .read_access(|_| true)
        .field(text("title").localized())
        .field(text("notes").read_access(notes_read_access).localized())
}

fn notes_read_access(args: FieldAccessArgs) -> bool {
    args.req.user.is_some()
}
