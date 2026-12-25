use cargohold::{Error, FieldAccessArgs, Result};

// Not ported yet: field-access-context/shared.ts:45
//
// ({ collection, global: g }) => {
//   pushAccessLog({
//     collectionSlug: collection?.slug,
//     fieldName,
//     globalSlug: g?.slug,
//     operation,
//     source,
//   })
//
//   return true
// }
pub fn access_create_probe_create_access(_: FieldAccessArgs) -> Result<bool> {
    Err(Error::not_implemented("field-access-context/shared.ts:45"))
}
