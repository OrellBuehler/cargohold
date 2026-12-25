use cargohold::{BeforeDeleteArgs, Collection, Error, Result, text};
use http::StatusCode;

pub fn before_delete_collection() -> Collection {
    Collection::new("before-delete-hooks")
        .before_delete(before_delete_hooks_before_delete)
        .field(text("title"))
        .versions(false)
}

fn before_delete_hooks_before_delete(args: BeforeDeleteArgs) -> Result<()> {
    Err(Error::api(
        format!("Test error: cannot delete document with ID {}", args.id),
        StatusCode::UNAUTHORIZED,
    ))
}

pub fn before_delete2_collection() -> Collection {
    Collection::new("before-delete-2-hooks")
        .before_delete(before_delete_2_hooks_before_delete)
        .field(text("title"))
        .versions(false)
}

fn before_delete_2_hooks_before_delete(args: BeforeDeleteArgs) -> Result<()> {
    Err(Error::internal(format!(
        "Test error: cannot delete document with ID {}",
        args.id
    ))
    .with_name("Error"))
}
