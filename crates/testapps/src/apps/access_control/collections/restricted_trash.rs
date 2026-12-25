use cargohold::{AccessArgs, Collection, CollectionAdmin, CollectionVersions, DocumentExt, text};

pub fn restricted_trash() -> Collection {
    Collection::new("restricted-trash")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .delete_access(restricted_trash_delete_access)
        .trash(true)
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

fn restricted_trash_delete_access(args: AccessArgs) -> bool {
    let email = args.user().and_then(|user| user.text("email"));
    email.is_some_and(|email| email.contains("dev@"))
}
