use cargohold::{
    Access, AccessArgs, Auth, Collection, Document, DocumentExt, ReadHookArgs, field, relationship,
    text,
};

use crate::apps::auth::api_key::collections::api_keys::describe_read;

pub fn jwt_users() -> Collection {
    Collection::new("jwt-users")
        .read_access(jwt_users_read_access)
        .auth(Auth::new().depth(1))
        .field(text("restrictedField").read_access(|_| false).save_to_jwt())
        .field(relationship(
            "restrictedRelationship",
            "restricted-relationships",
        ))
        .after_read(jwt_users_after_read)
}

fn jwt_users_read_access(args: AccessArgs) -> Access {
    match args.user() {
        Some(user) => field("id").equals(user["id"].clone()).into(),
        None => Access::Deny,
    }
}

fn jwt_users_after_read(args: ReadHookArgs) -> Document {
    let mut doc = args.doc;
    describe_read(&mut doc, &args.req);
    let has_value = doc
        .text("restrictedField")
        .is_some_and(|value| !value.is_empty());
    let transform = args.req.headers.get("x-auth-transform-jwt");
    if transform.is_some_and(|transform| transform == "true") && has_value {
        doc.insert("restrictedField".into(), "transformed value".into());
    }
    doc
}
