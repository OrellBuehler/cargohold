use cargohold::{AccessArgs, Collection, CollectionAdmin, CollectionVersions, DocumentExt, text};

pub fn differentiated_trash() -> Collection {
    Collection::new("differentiated-trash")
        .admin(CollectionAdmin::new().use_as_title("title"))
        .delete_access(differentiated_trash_delete_access)
        .trash(true)
        .field(text("title"))
        .versions(CollectionVersions::new().drafts(true))
}

fn differentiated_trash_delete_access(args: AccessArgs) -> bool {
    args.user().is_some_and(|user| {
        let email = user.text("email").unwrap_or_default();
        let deleted_at = args.data.as_ref().and_then(|data| data.get("deletedAt"));
        email.contains("dev@") || deleted_at.is_some_and(|time| !time.is_null())
    })
}
