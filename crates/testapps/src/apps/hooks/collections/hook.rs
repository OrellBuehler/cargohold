use cargohold::{
    AfterChangeArgs, BeforeChangeArgs, BeforeOperationArgs, BeforeValidateArgs, Collection,
    Document, Error, FieldHookArgs, FieldHookOutput, OperationArgs, ReadHookArgs, Result, checkbox,
};

pub fn hooks() -> Collection {
    Collection::new("hooks")
        .create_access(|_| true)
        .delete_access(|_| true)
        .read_access(|_| true)
        .update_access(|_| true)
        .before_operation(hooks_before_operation)
        .before_validate(hooks_before_validate)
        .before_change(hooks_before_change)
        .after_change(hooks_after_change)
        .before_read(hooks_before_read)
        .after_read(hooks_after_read)
        .field(
            checkbox("fieldBeforeValidate").before_validate(field_before_validate_before_validate),
        )
        .field(checkbox("fieldBeforeChange").before_change(field_before_change_before_change))
        .field(checkbox("fieldAfterChange").after_change(field_after_change_after_change))
        .field(checkbox("fieldAfterRead").after_read(field_after_read_after_read))
        .field(checkbox("collectionBeforeValidate"))
        .field(checkbox("collectionBeforeChange"))
        .field(checkbox("collectionAfterChange"))
        .field(checkbox("collectionBeforeRead"))
        .field(checkbox("collectionAfterRead"))
        .versions(false)
}

// Not ported yet: hooks/collections/Hook/index.ts:16
//
// ({ operation, req }) => {
//   if (
//     databaseAdapterSupportsTransactions({
//       adapter: process.env.PAYLOAD_DATABASE ?? 'mongodb',
//     }) &&
//     typeof req.payload.db.beginTransaction === 'function' &&
//     !req.transactionID &&
//     ['create', 'delete', 'update'].includes(operation)
//   ) {
//     throw new Error('transactionID is missing in beforeOperation hook')
//   }
// }
fn hooks_before_operation(_: BeforeOperationArgs) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented("hooks/collections/Hook/index.ts:16"))
}

// Not ported yet: hooks/collections/Hook/index.ts:29
//
// ({ data }) => validateHookOrder('collectionBeforeValidate', data)
fn hooks_before_validate(_: BeforeValidateArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/collections/Hook/index.ts:29"))
}

// Not ported yet: hooks/collections/Hook/index.ts:30
//
// ({ data }) => validateHookOrder('collectionBeforeChange', data)
fn hooks_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/collections/Hook/index.ts:30"))
}

// Not ported yet: hooks/collections/Hook/index.ts:32
//
// ({ doc, previousDoc }) => {
//   if (!previousDoc) {
//     throw new Error('previousDoc is missing in afterChange hook')
//   }
//   return validateHookOrder('collectionAfterChange', doc)
// }
fn hooks_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/collections/Hook/index.ts:32"))
}

// Not ported yet: hooks/collections/Hook/index.ts:39
//
// ({ doc }) => validateHookOrder('collectionBeforeRead', doc)
fn hooks_before_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/collections/Hook/index.ts:39"))
}

// Not ported yet: hooks/collections/Hook/index.ts:40
//
// ({ doc }) => validateHookOrder('collectionAfterRead', doc)
fn hooks_after_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/collections/Hook/index.ts:40"))
}

// Not ported yet: hooks/collections/Hook/index.ts:48
//
// ({ data }) => {
//   data.fieldBeforeValidate = true
//   validateHookOrder('fieldBeforeValidate', data)
//   return true
// }
fn field_before_validate_before_validate(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("hooks/collections/Hook/index.ts:48"))
}

// Not ported yet: hooks/collections/Hook/index.ts:61
//
// ({ data, operation, previousSiblingDoc, previousValue }) => {
//   if (operation === 'update') {
//     if (typeof previousValue === 'undefined') {
//       throw new Error('previousValue is missing in beforeChange hook')
//     }
//     if (!previousSiblingDoc) {
//       throw new Error('previousSiblingDoc is missing in beforeChange hook')
//     }
//   }
//   data.fieldBeforeChange = true
//   validateHookOrder('fieldBeforeChange', data)
//   return true
// }
fn field_before_change_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("hooks/collections/Hook/index.ts:61"))
}

// Not ported yet: hooks/collections/Hook/index.ts:82
//
// ({ data, previousDoc, previousSiblingDoc }) => {
//   data.fieldAfterChange = true
//   if (!previousDoc) {
//     throw new Error('previousDoc is missing in afterChange hook')
//   }
//   if (!previousSiblingDoc) {
//     throw new Error('previousSiblingDoc is missing in afterChange hook')
//   }
//   validateHookOrder('fieldAfterChange', data)
//   return true
// }
fn field_after_change_after_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("hooks/collections/Hook/index.ts:82"))
}

// Not ported yet: hooks/collections/Hook/index.ts:101
//
// ({ data }) => {
//   data.fieldAfterRead = true
//   validateHookOrder('fieldAfterRead', data)
//   return true
// }
fn field_after_read_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented(
        "hooks/collections/Hook/index.ts:101",
    ))
}
