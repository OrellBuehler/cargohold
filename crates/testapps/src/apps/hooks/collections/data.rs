use cargohold::{
    AfterChangeArgs, AfterOperationArgs, BeforeChangeArgs, BeforeOperationArgs, Collection,
    Document, Error, FieldHookArgs, FieldHookOutput, OperationArgs, OperationResult, ReadHookArgs,
    Result, text,
};

pub fn data_hooks() -> Collection {
    Collection::new("data-hooks")
        .read_access(|_| true)
        .create_access(|_| true)
        .delete_access(|_| true)
        .update_access(|_| true)
        .before_operation(data_hooks_before_operation)
        .before_change(data_hooks_before_change)
        .after_change(data_hooks_after_change)
        .before_read(data_hooks_before_read)
        .after_read(data_hooks_after_read)
        .after_operation(data_hooks_after_operation)
        .field(
            text("field_collectionAndField")
                .before_change(field_collection_and_field_before_change)
                .after_read(field_collection_and_field_after_read),
        )
        .field(text("collection_beforeOperation_collection"))
        .field(text("collection_beforeChange_collection"))
        .field(text("collection_afterChange_collection"))
        .field(text("collection_beforeRead_collection"))
        .field(text("collection_afterRead_collection"))
        .field(text("collection_afterOperation_collection"))
        .versions(false)
}

// Not ported yet: hooks/collections/Data/index.ts:15
//
// ({ context, collection, args }) => {
//   context['collection_beforeOperation_collection'] = JSON.stringify(collection)
//
//   return args
// }
fn data_hooks_before_operation(_: BeforeOperationArgs) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented("hooks/collections/Data/index.ts:15"))
}

// Not ported yet: hooks/collections/Data/index.ts:22
//
// ({ context, data, collection }) => {
//   context['collection_beforeChange_collection'] = JSON.stringify(collection)
//
//   return data
// }
fn data_hooks_before_change(_: BeforeChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/collections/Data/index.ts:22"))
}

// Not ported yet: hooks/collections/Data/index.ts:29
//
// ({ context, collection }) => {
//   context['collection_afterChange_collection'] = JSON.stringify(collection)
// }
fn data_hooks_after_change(_: AfterChangeArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/collections/Data/index.ts:29"))
}

// Not ported yet: hooks/collections/Data/index.ts:34
//
// ({ context, collection }) => {
//   context['collection_beforeRead_collection'] = JSON.stringify(collection)
// }
fn data_hooks_before_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/collections/Data/index.ts:34"))
}

// Not ported yet: hooks/collections/Data/index.ts:39
//
// ({ context, collection, doc }) => {
//   context['collection_afterRead_collection'] = JSON.stringify(collection)
//
//   return doc
// }
fn data_hooks_after_read(_: ReadHookArgs) -> Result<Option<Document>> {
    Err(Error::not_implemented("hooks/collections/Data/index.ts:39"))
}

// Not ported yet: hooks/collections/Data/index.ts:46
//
// ({ args, result, collection }) => {
//   if (args.req && args.req.context) {
//     args.req.context['collection_afterOperation_collection'] = JSON.stringify(collection)
//   }
//
//   if (args.req && args.req.context) {
//     for (const contextKey in args.req.context) {
//       if (contextKey.startsWith('collection_')) {
//         result[contextKey] = args.req.context[contextKey]
//       }
//     }
//   }
//   return result
// }
fn data_hooks_after_operation(_: AfterOperationArgs) -> Result<Option<OperationResult>> {
    Err(Error::not_implemented("hooks/collections/Data/index.ts:46"))
}

// Not ported yet: hooks/collections/Data/index.ts:68
//
// ({ collection, field, context, value }) => {
//   context['field_beforeChange_CollectionAndField'] =
//     JSON.stringify(collection) + JSON.stringify(field)
//
//   return value
// }
fn field_collection_and_field_before_change(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("hooks/collections/Data/index.ts:68"))
}

// Not ported yet: hooks/collections/Data/index.ts:76
//
// ({ collection, field, context }) => {
//   return (
//     (context['field_beforeChange_CollectionAndField'] as string) +
//     JSON.stringify(collection) +
//     JSON.stringify(field)
//   )
// }
fn field_collection_and_field_after_read(_: FieldHookArgs) -> Result<FieldHookOutput> {
    Err(Error::not_implemented("hooks/collections/Data/index.ts:76"))
}
