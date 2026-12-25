use cargohold::{BeforeOperationArgs, Collection, Error, OperationArgs, Result, Upload, text};

pub fn media_with_dynamic_prefix() -> Collection {
    Collection::new("media-with-dynamic-prefix")
        .field(text("tenant").required())
        .field(text("prefix"))
        .before_operation(media_with_dynamic_prefix_before_operation)
        .upload(
            Upload::new()
                .disable_local_storage(false)
                .filename_compound_index(["filename", "prefix"]),
        )
        .versions(false)
}

// Not ported yet: storage-s3/collections/MediaWithDynamicPrefix.ts:18
//
// ({ args, operation }) => {
//   if (operation === 'create') {
//     return {
//       ...args,
//       data: {
//         ...args.data,
//         prefix: `tenant-${args.data.tenant}`,
//       },
//     }
//   }
//   return args
// }
fn media_with_dynamic_prefix_before_operation(
    _: BeforeOperationArgs,
) -> Result<Option<OperationArgs>> {
    Err(Error::not_implemented(
        "storage-s3/collections/MediaWithDynamicPrefix.ts:18",
    ))
}
