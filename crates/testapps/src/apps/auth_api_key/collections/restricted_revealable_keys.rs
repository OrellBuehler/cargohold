use cargohold::{
    Access, AccessArgs, ApiKeys, Auth, Collection, CollectionVersions, FieldAccessArgs, FieldAdmin,
    Where, checkbox, field, text,
};

pub fn restricted_revealable_keys() -> Collection {
    Collection::new("restrictedRevealableKeys")
        .read_access(restricted_revealable_keys_read_access)
        .update_access(restricted_revealable_keys_update_access)
        .auth(
            Auth::new()
                .disable_local_strategy(true)
                .use_api_key(ApiKeys { reveal: true }),
        )
        .field(text("apiKey").update_access(api_key_update_access))
        .field(checkbox("denyCollectionReadAccess").admin(FieldAdmin::new().hidden(true)))
        .field(checkbox("denyAPIKeyUpdateAccess").admin(FieldAdmin::new().hidden(true)))
        .field(checkbox("denyCollectionUpdateAccess").admin(FieldAdmin::new().hidden(true)))
        .versions(CollectionVersions::new().drafts(true))
}

fn restricted_revealable_keys_read_access(args: AccessArgs) -> Access {
    user_and(&args, field("denyCollectionReadAccess").not_equals(true))
}

fn restricted_revealable_keys_update_access(args: AccessArgs) -> Access {
    user_and(&args, field("denyCollectionUpdateAccess").not_equals(true))
}

fn api_key_update_access(args: FieldAccessArgs) -> bool {
    !args.doc.is_some_and(|doc| {
        doc.contains_key("apiKey") || doc.get("denyAPIKeyUpdateAccess") == Some(&true.into())
    })
}

fn user_and(args: &AccessArgs, filter: Where) -> Access {
    match args.user() {
        Some(_) => filter.into(),
        None => Access::Deny,
    }
}
