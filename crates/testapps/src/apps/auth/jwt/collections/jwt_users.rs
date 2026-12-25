use cargohold::{
    Access, AccessArgs, Auth, Collection, Document, Error, ReadHookArgs, Result, relationship, text,
};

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

// Not ported yet: auth/jwt/collections/JWTUsers.ts:8
//
// ({ req }) => (req.user ? { id: { equals: req.user.id } } : false)
fn jwt_users_read_access(_: AccessArgs) -> Result<Access> {
    Err(Error::not_implemented("auth/jwt/collections/JWTUsers.ts:8"))
}

// Not ported yet: auth/jwt/collections/JWTUsers.ts:30
//
// ({ doc, req }) => ({
//   ...doc,
//   ...(req.headers.get('x-auth-transform-jwt') === 'true' && doc.restrictedField
//     ? { restrictedField: 'transformed value' }
//     : {}),
//   authReadHookFallbackLocale: req.fallbackLocale,
//   authReadHookLocale: req.locale,
//   authReadHookRan: doc.restrictedField === 'restricted value',
//   authReadHookRelationshipValue:
//     doc.restrictedRelationship && typeof doc.restrictedRelationship === 'object'
//       ? doc.restrictedRelationship.publicField
//       : undefined,
// })
fn jwt_users_after_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "auth/jwt/collections/JWTUsers.ts:30",
    ))
}
