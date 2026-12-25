use cargohold::{Collection, email, text};

pub fn emails_collection() -> Collection {
    Collection::new("emails")
        .create_access(|_| true)
        .update_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .field(email("email").unique().required())
        .field(text("name"))
        .versions(false)
}
