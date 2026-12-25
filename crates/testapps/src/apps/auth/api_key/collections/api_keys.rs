use cargohold::{Auth, Collection, Document, Error, ReadHookArgs, Result, relationship, text};

pub fn api_keys() -> Collection {
    Collection::new("api-keys")
        .read_access(|_| true)
        .auth(
            Auth::new()
                .depth(1)
                .disable_local_strategy(true)
                .use_api_key(true),
        )
        .field(text("restrictedField").read_access(|_| false))
        .field(relationship(
            "restrictedRelationship",
            "restricted-relationships",
        ))
        .after_read(api_keys_after_read)
        .before_read(api_keys_before_read)
        .versions(true)
}

// Not ported yet: auth/api-key/collections/APIKeys.ts:31
//
// ({ doc, req }) => ({
//   ...doc,
//   authReadHookFallbackLocale: req.fallbackLocale,
//   authReadHookHasAPIKey: Object.prototype.hasOwnProperty.call(doc, 'apiKey'),
//   authReadHookHasAPIKeyIndex: Object.prototype.hasOwnProperty.call(doc, 'apiKeyIndex'),
//   authReadHookLocale: req.locale,
//   authReadHookRan: doc.restrictedField === 'restricted value',
//   authReadHookRelationshipValue:
//     doc.restrictedRelationship && typeof doc.restrictedRelationship === 'object'
//       ? doc.restrictedRelationship.publicField
//       : undefined,
// })
fn api_keys_after_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "auth/api-key/collections/APIKeys.ts:31",
    ))
}

// Not ported yet: auth/api-key/collections/APIKeys.ts:45
//
// ({ doc }) => ({
//   ...doc,
//   authBeforeReadHookHasAPIKey: Object.prototype.hasOwnProperty.call(doc, 'apiKey'),
//   authBeforeReadHookHasAPIKeyIndex: Object.prototype.hasOwnProperty.call(doc, 'apiKeyIndex'),
// })
fn api_keys_before_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented(
        "auth/api-key/collections/APIKeys.ts:45",
    ))
}
